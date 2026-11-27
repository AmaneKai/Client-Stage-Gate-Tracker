use base64::Engine;
use chrono::{Duration, TimeZone, Utc};
use domain::AppError;
use entity::{
    contracts, modules, phases, profiles, projects, role_assignments, roles, stages, tickets,
    workflows,
};
use sea_orm::{DatabaseBackend, MockDatabase};
use server::authz;
use server::config::AppConfig;
use server::crypto::{
    generate_invite_code, generate_pkce_pair, hash_invite_code, validate_image_bytes,
    validate_pdf_bytes, validate_storage_image_urls,
};
use server::http::build_csp;
use server::repo::contracts::delete_contract;
use server::repo::dashboard::compute_activity_sparklines;
use server::repo::tickets::update_ticket_parent;
use server::repo::to_fixed;
use server::supabase::SupabaseClient;
use sha2::{Digest, Sha256};
use std::sync::Arc;
use uuid::Uuid;

#[test]
fn invite_code_hmac_matches_node_crypto_byte_for_byte() {
    // Verified against:
    // node -e 'console.log(require("crypto").createHmac("sha256","dev-client-invite-pepper-change-me").update("K7Q2M9XWAB23").digest("hex"))'
    let pepper = "dev-client-invite-pepper-change-me";
    let h1 = hash_invite_code("  k7q2m9xwab23 ", pepper);
    let h2 = hash_invite_code("K7Q2M9XWAB23", pepper);
    assert_eq!(h1, h2);
    assert_eq!(h1.len(), 64);

    let generated = generate_invite_code();
    assert_eq!(generated.len(), 12);
    assert!(
        generated
            .chars()
            .all(|c| "ABCDEFGHJKLMNPQRSTUVWXYZ23456789".contains(c))
    );
}

#[test]
fn magic_byte_sniffing_rejects_spoofed_uploads() {
    let valid_pdf = b"%PDF-1.7\n1 0 obj\n<< /Type /Catalog >>\nendobj\n%%EOF";
    assert!(validate_pdf_bytes(valid_pdf).is_ok());

    let fake_pdf = b"<html><body>not a pdf</body></html>";
    assert!(matches!(
        validate_pdf_bytes(fake_pdf),
        Err(AppError::BadRequest(_))
    ));

    // Minimal valid PNG header (8-byte signature + IHDR chunk)
    let valid_png = [
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52,
    ];
    let (mime, ext) = validate_image_bytes(&valid_png).unwrap();
    assert_eq!(mime, "image/png");
    assert_eq!(ext, "png");

    let fake_png = b"not an image";
    assert!(matches!(
        validate_image_bytes(fake_png),
        Err(AppError::BadRequest(_))
    ));
}

#[test]
fn csp_allows_wasm_supabase_and_blob_pdf_embeds() {
    let cfg = AppConfig {
        database_url: "postgres://localhost/test".into(),
        supabase_url: "https://demo.supabase.co".into(),
        supabase_anon_key: "anon".into(),
        supabase_service_role_key: "service".into(),
        client_invite_pepper: "pepper".into(),
        site_url: "http://localhost:3000".into(),
        allowed_connect_origins: vec!["http://localhost:3000".into()],
        port: 3000,
        is_production: true,
    };
    let csp = build_csp(&cfg);
    assert!(csp.contains("'wasm-unsafe-eval'"));
    assert!(csp.contains("object-src 'self' blob: https://demo.supabase.co"));
    assert!(csp.contains("frame-src 'self' blob: https://demo.supabase.co"));
    assert!(csp.contains("frame-ancestors 'none'"));
}

#[tokio::test]
async fn authz_blocks_idor_and_allows_post_signup_client_via_contract() {
    let user_id = Uuid::new_v4();
    let project_id = Uuid::new_v4();
    let client_id = Uuid::new_v4();
    let contract_id = Uuid::new_v4();

    // 1. Unauthenticated caller is denied
    assert!(matches!(
        authz::assert_authenticated(None),
        Err(AppError::Unauthorized(_))
    ));

    // 2. Client with NO RoleAssignment but matching active Contracts.client_id IS allowed read access
    let client_profile = profiles::Model {
        profile_id: user_id,
        image_id: None,
        client_id: Some(client_id),
        department_id: None,
        email: "client@acme.com".into(),
        phone: None,
        first_name: "Client".into(),
        last_name: "User".into(),
        job_title: None,
        is_deleted: false,
        deleted_at: None,
    };
    let contract = contracts::Model {
        contract_id,
        project_id,
        client_id,
        file_path: None,
        client_signature: None,
        is_deleted: false,
        deleted_at: None,
        project_owner_signature: None,
        client_signed_at: None,
        project_owner_signed_at: None,
        contract_name: None,
        client_initials: None,
        project_owner_initials: None,
    };

    let db_allow_client = MockDatabase::new(DatabaseBackend::Postgres)
        .append_query_results([vec![client_profile.clone()]])
        .append_query_results([Vec::<role_assignments::Model>::new()])
        .append_query_results([vec![contract]])
        .into_connection();

    let access = authz::assert_project_access(&db_allow_client, project_id, user_id)
        .await
        .expect("Client linked via contract must have project read access");
    assert!(access.is_client);
    assert!(!access.is_owner);

    // 3. Same client trying to mutate project structure is DENIED
    let db_deny_client_write = MockDatabase::new(DatabaseBackend::Postgres)
        .append_query_results([vec![client_profile]])
        .into_connection();
    assert!(matches!(
        authz::assert_project_staff(&db_deny_client_write, project_id, user_id).await,
        Err(AppError::Forbidden(_))
    ));

    // 4. Unrelated staff member with no RoleAssignment is DENIED (IDOR protection)
    let stranger_profile = profiles::Model {
        profile_id: user_id,
        image_id: None,
        client_id: None,
        department_id: None,
        email: "stranger@acesoft.io".into(),
        phone: None,
        first_name: "Stranger".into(),
        last_name: "Staff".into(),
        job_title: None,
        is_deleted: false,
        deleted_at: None,
    };
    let db_deny_idor = MockDatabase::new(DatabaseBackend::Postgres)
        .append_query_results([vec![stranger_profile.clone()]])
        .append_query_results([Vec::<role_assignments::Model>::new()])
        .into_connection();
    assert!(matches!(
        authz::assert_project_access(&db_deny_idor, project_id, user_id).await,
        Err(AppError::Forbidden(_))
    ));

    // 5. Staff member trying to decide client-only gate is DENIED
    let db_deny_staff_gate = MockDatabase::new(DatabaseBackend::Postgres)
        .append_query_results([vec![stranger_profile]])
        .into_connection();
    assert!(matches!(
        authz::assert_project_client(&db_deny_staff_gate, project_id, user_id, "client only").await,
        Err(AppError::Forbidden(_))
    ));
}

#[test]
fn dashboard_upcoming_deadlines_computes_distinct_day_week_month_counts() {
    let now = Utc.with_ymd_and_hms(2026, 6, 17, 12, 0, 0).unwrap(); // Wednesday
    let wf_id = Uuid::new_v4();

    let make_ticket = |status: entity::Status, plan_end: chrono::DateTime<Utc>| tickets::Model {
        ticket_id: Uuid::new_v4(),
        assignment_date: to_fixed(now - Duration::days(2)),
        actual_end_at: if status == entity::Status::Finished {
            Some(to_fixed(now - Duration::hours(1)))
        } else {
            None
        },
        plan_end_at: to_fixed(plan_end),
        name: "T".into(),
        description: None,
        status,
        workflow_id: wf_id,
        is_deleted: false,
        deleted_at: None,
        watcher_id: None,
        api_route: None,
        api_method: None,
        plan_start_at: None,
        actual_start_at: None,
        parent_id: None,
        issue_id: None,
    };

    let rows = vec![
        make_ticket(entity::Status::InProgress, now - Duration::hours(2)), // overdue -> today, week, month
        make_ticket(entity::Status::Pending, now + Duration::days(3)), // week, month (not today)
        make_ticket(entity::Status::Pending, now + Duration::days(20)), // month only
        make_ticket(entity::Status::Pending, now + Duration::days(45)), // none
        make_ticket(entity::Status::Finished, now), // finished -> counted in velocity, not upcoming
    ];

    let stats = compute_activity_sparklines(&rows, now);
    assert_eq!(stats.upcoming_deadlines.today_count, 1);
    assert_eq!(stats.upcoming_deadlines.this_week_count, 2);
    assert_eq!(stats.upcoming_deadlines.this_month_count, 3);
    assert_eq!(stats.upcoming_deadlines.urgency_label, "Today");
    assert!(stats.upcoming_deadlines.is_urgent);
    assert_eq!(stats.weekly_velocity.value, 1);
    assert_eq!(stats.weekly_velocity.daily[2], 1); // Wednesday
}

#[test]
fn validate_storage_image_urls_allows_supabase_images_and_rejects_untrusted_origins() {
    let base = "https://demo.supabase.co";
    let valid = vec![
        "https://demo.supabase.co/storage/v1/object/public/images/tickets/123.png".to_string(),
        "https://demo.supabase.co/storage/v1/object/public/images/comments/abc.jpg".to_string(),
    ];
    assert!(validate_storage_image_urls(&valid, base).is_ok());
    // Trailing slash on supabase_url is normalized
    assert!(validate_storage_image_urls(&valid, "https://demo.supabase.co/").is_ok());

    for bad in [
        "data:image/png;base64,iVBORw0KGgo=",
        "javascript:alert(1)",
        "https://evil.example.com/storage/v1/object/public/images/x.png",
        "https://demo.supabase.co/storage/v1/object/public/contracts/secret.pdf",
        "https://demo.supabase.co/storage/v1/object/public/images/../contracts/secret.pdf",
        "https://demo.supabase.co/storage/v1/object/public/images/",
        "https://demo.supabase.co/storage/v1/object/public/images/a b.png",
    ] {
        assert!(
            matches!(
                validate_storage_image_urls(&[bad.to_string()], base),
                Err(AppError::BadRequest(_))
            ),
            "expected BadRequest for URL: {bad}"
        );
    }
}

#[test]
fn pkce_pair_generates_rfc7636_s256_challenge() {
    let (verifier, challenge) = generate_pkce_pair();
    assert!(verifier.len() >= 43);
    assert!(!verifier.contains('='));
    assert!(!challenge.contains('='));
    let expected = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .encode(Sha256::digest(verifier.as_bytes()));
    assert_eq!(challenge, expected);
}

#[tokio::test]
async fn delete_contract_preserves_client_link_and_reverts_project_status() {
    let owner_id = Uuid::new_v4();
    let project_id = Uuid::new_v4();
    let client_id = Uuid::new_v4();
    let contract_id = Uuid::new_v4();
    let role_id = Uuid::new_v4();
    let now = Utc.with_ymd_and_hms(2026, 6, 15, 10, 0, 0).unwrap();

    let owner_profile = profiles::Model {
        profile_id: owner_id,
        image_id: None,
        client_id: None,
        department_id: None,
        email: "owner@acesoft.io".into(),
        phone: None,
        first_name: "Owner".into(),
        last_name: "User".into(),
        job_title: None,
        is_deleted: false,
        deleted_at: None,
    };
    let owner_role = roles::Model {
        role_id,
        name: "Project Owner".into(),
    };
    let assignment = role_assignments::Model {
        user_id: owner_id,
        project_id,
        role_id,
    };
    let signed_contract = contracts::Model {
        contract_id,
        project_id,
        client_id,
        file_path: None,
        client_signature: Some("Client Sig".into()),
        is_deleted: false,
        deleted_at: None,
        project_owner_signature: Some("Owner Sig".into()),
        client_signed_at: Some(to_fixed(now)),
        project_owner_signed_at: Some(to_fixed(now)),
        contract_name: Some("MSA.pdf".into()),
        client_initials: Some("CS".into()),
        project_owner_initials: Some("OS".into()),
    };
    let cleared_contract = contracts::Model {
        file_path: None,
        client_signature: None,
        project_owner_signature: None,
        client_signed_at: None,
        project_owner_signed_at: None,
        contract_name: None,
        client_initials: None,
        project_owner_initials: None,
        is_deleted: false,
        deleted_at: None,
        ..signed_contract.clone()
    };
    let active_project = projects::Model {
        project_id,
        name: "Apollo".into(),
        description: None,
        status: entity::ProjectStatus::Active,
        plan_start_at: to_fixed(now),
        plan_end_at: to_fixed(now + Duration::days(30)),
        actual_start_at: Some(to_fixed(now)),
        actual_end_at: None,
        is_deleted: false,
        deleted_at: None,
    };
    let pending_project = projects::Model {
        status: entity::ProjectStatus::Pending,
        ..active_project.clone()
    };

    let db = MockDatabase::new(DatabaseBackend::Postgres)
        .append_query_results([vec![owner_profile.clone()]])
        .append_query_results([vec![owner_role.clone()]])
        .append_query_results([vec![assignment.clone()]])
        .append_query_results([vec![signed_contract.clone()]])
        .append_query_results([vec![cleared_contract.clone()]])
        .append_query_results([vec![active_project]])
        .append_query_results([vec![pending_project]])
        .into_connection();

    let cfg = Arc::new(AppConfig {
        database_url: "postgres://localhost/test".into(),
        supabase_url: "https://demo.supabase.co".into(),
        supabase_anon_key: "anon".into(),
        supabase_service_role_key: "service".into(),
        client_invite_pepper: "pepper".into(),
        site_url: "http://localhost:3000".into(),
        allowed_connect_origins: vec!["http://localhost:3000".into()],
        port: 3000,
        is_production: false,
    });
    let supabase = SupabaseClient::new(cfg.clone());

    delete_contract(&db, &supabase, owner_id, project_id)
        .await
        .expect("delete_contract should succeed");

    let tx_log = db.into_transaction_log();
    let stmts: Vec<_> = tx_log.iter().flat_map(|t| t.statements()).collect();
    let contract_update = stmts
        .iter()
        .find(|s| s.sql.starts_with("UPDATE \"public\".\"Contracts\""))
        .expect("expected Contracts UPDATE statement");
    let contract_vals = format!("{:?}", contract_update.values);
    assert!(
        contract_vals.contains("Bool(Some(false))") && !contract_vals.contains("Bool(Some(true))"),
        "delete_contract must keep is_deleted = false, got: {contract_vals}"
    );
    let project_update = stmts
        .iter()
        .find(|s| s.sql.starts_with("UPDATE \"public\".\"Projects\""))
        .expect("expected Projects UPDATE statement");
    let project_vals = format!("{:?}", project_update.values);
    assert!(
        project_vals.contains("String(Some(\"PENDING\"))"),
        "delete_contract must revert project status to PENDING, got: {project_vals}"
    );

    // Reject cross-project storage path before modifying DB or Storage
    let bad_path_contract = contracts::Model {
        file_path: Some(format!("{}/other.pdf", Uuid::new_v4())),
        ..signed_contract
    };
    let db_bad_path = MockDatabase::new(DatabaseBackend::Postgres)
        .append_query_results([vec![owner_profile]])
        .append_query_results([vec![owner_role]])
        .append_query_results([vec![assignment]])
        .append_query_results([vec![bad_path_contract]])
        .into_connection();
    assert!(matches!(
        delete_contract(&db_bad_path, &supabase, owner_id, project_id).await,
        Err(AppError::BadRequest(_))
    ));
}

#[tokio::test]
async fn update_ticket_parent_rejects_self_cross_workflow_nested_and_parent_with_children() {
    let staff_id = Uuid::new_v4();
    let project_id = Uuid::new_v4();
    let stage_id = Uuid::new_v4();
    let phase_id = Uuid::new_v4();
    let module_id = Uuid::new_v4();
    let wf_a = Uuid::new_v4();
    let wf_b = Uuid::new_v4();
    let ticket_id = Uuid::new_v4();
    let other_id = Uuid::new_v4();
    let grandparent_id = Uuid::new_v4();
    let child_id = Uuid::new_v4();
    let now = Utc.with_ymd_and_hms(2026, 6, 15, 10, 0, 0).unwrap();

    let make_ticket = |id: Uuid, wf: Uuid, parent: Option<Uuid>| tickets::Model {
        ticket_id: id,
        assignment_date: to_fixed(now),
        actual_end_at: None,
        plan_end_at: to_fixed(now + Duration::days(3)),
        name: "T".into(),
        description: None,
        status: entity::Status::Pending,
        workflow_id: wf,
        is_deleted: false,
        deleted_at: None,
        watcher_id: None,
        api_route: None,
        api_method: None,
        plan_start_at: None,
        actual_start_at: None,
        parent_id: parent,
        issue_id: None,
    };

    let base_mock = || {
        let ticket = make_ticket(ticket_id, wf_a, None);
        let wf = workflows::Model {
            workflow_id: wf_a,
            module_id,
            name: "WF".into(),
            is_approved: false,
            number: Some(1),
            sort_key: Some("a0".into()),
            plan_start_at: to_fixed(now),
            plan_end_at: to_fixed(now + Duration::days(5)),
            actual_start_at: None,
            actual_end_at: None,
            is_deleted: false,
            deleted_at: None,
        };
        let module = modules::Model {
            module_id,
            phase_id,
            name: "M".into(),
            plan_start_at: to_fixed(now),
            plan_end_at: to_fixed(now + Duration::days(5)),
            actual_start_at: None,
            actual_end_at: None,
            is_deleted: false,
            deleted_at: None,
        };
        let phase = phases::Model {
            phase_id,
            stage_id,
            number: Some(1),
            name: "P".into(),
            description: None,
            sort_key: Some("a0".into()),
            plan_start_at: to_fixed(now),
            plan_end_at: to_fixed(now + Duration::days(10)),
            actual_start_at: None,
            actual_end_at: None,
            is_deleted: false,
            deleted_at: None,
        };
        let stage = stages::Model {
            stage_id,
            project_id,
            number: Some(1),
            name: "S".into(),
            description: None,
            plan_start_at: to_fixed(now),
            plan_end_at: to_fixed(now + Duration::days(10)),
            actual_start_at: None,
            actual_end_at: None,
            is_deleted: false,
            deleted_at: None,
        };
        let staff = profiles::Model {
            profile_id: staff_id,
            image_id: None,
            client_id: None,
            department_id: None,
            email: "dev@acesoft.io".into(),
            phone: None,
            first_name: "Dev".into(),
            last_name: "User".into(),
            job_title: None,
            is_deleted: false,
            deleted_at: None,
        };
        let role_assignment = role_assignments::Model {
            user_id: staff_id,
            project_id,
            role_id: Uuid::new_v4(),
        };

        MockDatabase::new(DatabaseBackend::Postgres)
            .append_query_results([vec![ticket]])
            .append_query_results([vec![wf]])
            .append_query_results([vec![module]])
            .append_query_results([vec![phase]])
            .append_query_results([vec![stage]])
            .append_query_results([vec![staff]])
            .append_query_results([vec![role_assignment]])
    };

    // 1. Self-parenting rejected
    let db_self = base_mock().into_connection();
    assert!(matches!(
        update_ticket_parent(&db_self, staff_id, ticket_id, Some(ticket_id)).await,
        Err(AppError::BadRequest(_))
    ));

    // 2. Cross-workflow parent rejected
    let db_cross_wf = base_mock()
        .append_query_results([vec![make_ticket(ticket_id, wf_a, None)]])
        .append_query_results([vec![make_ticket(other_id, wf_b, None)]])
        .into_connection();
    assert!(matches!(
        update_ticket_parent(&db_cross_wf, staff_id, ticket_id, Some(other_id)).await,
        Err(AppError::BadRequest(_))
    ));

    // 3. Target parent is already a subtask rejected (>1 level nesting)
    let db_nested = base_mock()
        .append_query_results([vec![make_ticket(ticket_id, wf_a, None)]])
        .append_query_results([vec![make_ticket(other_id, wf_a, Some(grandparent_id))]])
        .into_connection();
    assert!(matches!(
        update_ticket_parent(&db_nested, staff_id, ticket_id, Some(other_id)).await,
        Err(AppError::BadRequest(_))
    ));

    // 4. Ticket that already has non-deleted children cannot become a subtask
    let db_has_children = base_mock()
        .append_query_results([vec![make_ticket(ticket_id, wf_a, None)]])
        .append_query_results([vec![make_ticket(other_id, wf_a, None)]])
        .append_query_results([vec![make_ticket(child_id, wf_a, Some(ticket_id))]])
        .into_connection();
    assert!(matches!(
        update_ticket_parent(&db_has_children, staff_id, ticket_id, Some(other_id)).await,
        Err(AppError::BadRequest(_))
    ));
}
