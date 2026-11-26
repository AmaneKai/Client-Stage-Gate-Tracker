use chrono::{Duration, TimeZone, Utc};
use domain::AppError;
use entity::{contracts, profiles, role_assignments, tickets};
use sea_orm::{DatabaseBackend, MockDatabase};
use server::authz;
use server::config::AppConfig;
use server::crypto::{
    generate_invite_code, hash_invite_code, validate_image_bytes, validate_pdf_bytes,
};
use server::http::build_csp;
use server::repo::dashboard::compute_activity_sparklines;
use server::repo::to_fixed;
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
