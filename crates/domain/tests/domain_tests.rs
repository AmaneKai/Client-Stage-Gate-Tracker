use chrono::{Duration, TimeZone, Utc};
use domain::*;
use garde::Validate;
use uuid::Uuid;

#[test]
fn fractional_keys_match_rocicorp_sequence() {
    let k0 = generate_key_between(None, None).unwrap();
    assert_eq!(k0, "a0");
    let k1 = generate_key_between(Some(&k0), None).unwrap();
    assert_eq!(k1, "a1");
    let k2 = generate_key_between(Some(&k1), None).unwrap();
    assert_eq!(k2, "a2");
    let mid = generate_key_between(Some(&k0), Some(&k1)).unwrap();
    assert!(k0 < mid && mid < k1, "expected {k0} < {mid} < {k1}");
    let before = generate_key_between(None, Some(&k0)).unwrap();
    assert!(before < k0, "expected {before} < {k0}");
}

#[test]
fn reorder_by_sort_key_produces_valid_lexicographic_order() {
    let id1 = Uuid::new_v4();
    let id2 = Uuid::new_v4();
    let id3 = Uuid::new_v4();
    let siblings = vec![
        SortableSibling {
            id: id1,
            sort_key: Some("a0".to_string()),
        },
        SortableSibling {
            id: id2,
            sort_key: Some("a1".to_string()),
        },
        SortableSibling {
            id: id3,
            sort_key: Some("a2".to_string()),
        },
    ];
    // Move id3 to position 2 (between a0 and a1)
    let outcome = reorder_by_sort_key(&siblings, id3, 2).unwrap();
    match outcome {
        ReorderOutcome::Moved(key) => {
            assert!("a0" < key.as_str() && key.as_str() < "a1");
        }
        other => panic!("Expected Moved, got {other:?}"),
    }
    // Same position -> Unchanged
    assert_eq!(
        reorder_by_sort_key(&siblings, id2, 2).unwrap(),
        ReorderOutcome::Unchanged
    );
    // Out of bounds
    assert!(reorder_by_sort_key(&siblings, id1, 0).is_err());
    assert!(reorder_by_sort_key(&siblings, id1, 4).is_err());
}

#[test]
fn ticket_status_transitions_match_exact_spec() {
    let now = Utc.with_ymd_and_hms(2026, 6, 15, 10, 0, 0).unwrap();

    let p_to_ip = compute_actual_dates(TicketStatus::Pending, TicketStatus::InProgress, now);
    assert_eq!(p_to_ip.actual_start_at, Some(Some(now)));
    assert_eq!(p_to_ip.actual_end_at, None);

    let p_to_fin = compute_actual_dates(TicketStatus::Pending, TicketStatus::Finished, now);
    assert_eq!(p_to_fin.actual_start_at, Some(Some(now)));
    assert_eq!(p_to_fin.actual_end_at, Some(Some(now)));

    let ip_to_fin = compute_actual_dates(TicketStatus::InProgress, TicketStatus::Finished, now);
    assert_eq!(ip_to_fin.actual_start_at, None);
    assert_eq!(ip_to_fin.actual_end_at, Some(Some(now)));

    let fin_to_ip = compute_actual_dates(TicketStatus::Finished, TicketStatus::InProgress, now);
    assert_eq!(fin_to_ip.actual_start_at, None);
    assert_eq!(fin_to_ip.actual_end_at, Some(None));

    let fin_to_p = compute_actual_dates(TicketStatus::Finished, TicketStatus::Pending, now);
    assert_eq!(fin_to_p.actual_start_at, Some(None));
    assert_eq!(fin_to_p.actual_end_at, Some(None));

    let ip_to_p = compute_actual_dates(TicketStatus::InProgress, TicketStatus::Pending, now);
    assert_eq!(ip_to_p.actual_start_at, Some(None));
    assert_eq!(ip_to_p.actual_end_at, None);
}

#[test]
fn issue_ticket_sync_and_soft_delete_rules() {
    assert_eq!(derive_issue_status(None), IssueStatus::Unlinked);
    assert_eq!(
        derive_issue_status(Some(TicketStatus::Pending)),
        IssueStatus::Linked
    );
    assert_eq!(
        derive_issue_status(Some(TicketStatus::InProgress)),
        IssueStatus::Linked
    );
    assert_eq!(
        derive_issue_status(Some(TicketStatus::Finished)),
        IssueStatus::Resolved
    );

    assert!(should_keep_link_on_delete(TicketStatus::Finished));
    assert!(!should_keep_link_on_delete(TicketStatus::Pending));
    assert!(!should_keep_link_on_delete(TicketStatus::InProgress));
}

#[test]
fn date_rollup_propagates_through_workflow_module_and_phase() {
    let t0 = Utc.with_ymd_and_hms(2026, 1, 1, 9, 0, 0).unwrap();
    let t1 = t0 + Duration::days(3);
    let t2 = t0 + Duration::days(5);
    let t3 = t0 + Duration::days(7);

    let wf = rollup_workflow_dates(&[
        TicketRollupInput {
            status: TicketStatus::Finished,
            plan_start_at: Some(t0),
            plan_end_at: t2,
            actual_start_at: Some(t0),
            actual_end_at: Some(t1),
        },
        TicketRollupInput {
            status: TicketStatus::InProgress,
            plan_start_at: Some(t1),
            plan_end_at: t3,
            actual_start_at: Some(t1),
            actual_end_at: None,
        },
    ]);
    assert_eq!(wf.plan_start_at, Some(t0));
    assert_eq!(wf.plan_end_at, Some(t3));
    assert_eq!(wf.actual_start_at, Some(t0));
    assert_eq!(wf.actual_end_at, None); // one ticket still in progress

    let wf_done = rollup_workflow_dates(&[TicketRollupInput {
        status: TicketStatus::Finished,
        plan_start_at: Some(t0),
        plan_end_at: t2,
        actual_start_at: Some(t0),
        actual_end_at: Some(t2),
    }]);
    assert_eq!(wf_done.actual_end_at, Some(t2));

    let phase = rollup_container_dates(&[
        ChildRollupInput {
            plan_start_at: Some(t0),
            plan_end_at: Some(t2),
            actual_start_at: Some(t0),
            actual_end_at: Some(t1),
        },
        ChildRollupInput {
            plan_start_at: Some(t1),
            plan_end_at: Some(t3),
            actual_start_at: Some(t1),
            actual_end_at: Some(t2),
        },
    ]);
    assert_eq!(phase.actual_start_at, Some(t0));
    assert_eq!(phase.actual_end_at, Some(t2));
}

#[test]
fn gate_contract_and_project_status_rules() {
    let t1 = Utc.with_ymd_and_hms(2026, 2, 1, 10, 0, 0).unwrap();
    let t2 = Utc.with_ymd_and_hms(2026, 2, 2, 10, 0, 0).unwrap();

    assert_eq!(contract_signed_start(Some(t1), None), None);
    assert_eq!(contract_signed_start(Some(t1), Some(t2)), Some(t2));

    assert_eq!(derive_next_gate_number(&[]), 1);
    assert_eq!(derive_next_gate_number(&[Some(1), Some(3), None]), 4);
    assert!(all_phases_finished(&[]));
    assert!(all_phases_finished(&[Some(t1), Some(t2)]));
    assert!(!all_phases_finished(&[Some(t1), None]));

    assert_eq!(compute_project_status(false, 2, 2), ProjectStatus::Pending);
    assert_eq!(compute_project_status(true, 2, 1), ProjectStatus::Active);
    assert_eq!(compute_project_status(true, 2, 2), ProjectStatus::Completed);
    assert_eq!(compute_project_status(true, 0, 0), ProjectStatus::Active);

    assert_eq!(derive_initials("Jean Gunnhildr"), "JG");
    assert_eq!(derive_initials("Albedo"), "A");
    assert_eq!(derive_initials(""), "");
    assert_eq!(get_initials(""), "?");
}

#[test]
fn garde_validation_rules_work() {
    let now = Utc::now();
    let bad_project = ProjectCreateInput {
        name: "My Project".to_string(),
        description: String::new(),
        client_id: Uuid::new_v4(),
        plan_start: now + Duration::days(2),
        plan_end: now,
    };
    assert!(bad_project.validate().is_err());

    let bad_issue = IssueCreateInput {
        project_id: Uuid::new_v4(),
        name: "Broken button".to_string(),
        issue_type: "other".to_string(),
        specific_type: "   ".to_string(),
        urgency: IssueUrgency::High,
        description: String::new(),
        system_env: String::new(),
        time_of_error: None,
        steps: vec![],
    };
    assert!(bad_issue.validate().is_err());

    let good_signup = StaffSignupInput {
        first_name: "Jean".to_string(),
        last_name: "Gunnhildr".to_string(),
        email: "jean@acesoft.io".to_string(),
        phone: "+15551234567".to_string(),
        job_title: "Product Director".to_string(),
        invite_code: "K7Q2M9XWAB23".to_string(),
        password: "password123".to_string(),
        confirm_password: "password123".to_string(),
    };
    assert!(good_signup.validate().is_ok());
}

#[test]
fn phone_number_parsing_matches_longest_prefix_and_preserves_unknown() {
    // Longest dial code wins (+971 and +63 before +1)
    assert_eq!(
        parse_phone_number("+971 501234567"),
        ("+971", "501234567".to_string())
    );
    assert_eq!(
        parse_phone_number("+639171234567"),
        ("+63", "9171234567".to_string())
    );
    assert_eq!(
        parse_phone_number("+44 7700900123"),
        ("+44", "7700900123".to_string())
    );
    assert_eq!(
        parse_phone_number("+1 5551234567"),
        ("+1", "5551234567".to_string())
    );
    // Unknown country code is preserved untouched in the local part rather than stripped/overwritten
    assert_eq!(
        parse_phone_number("+880 1712345678"),
        ("+1", "+880 1712345678".to_string())
    );
    assert_eq!(
        parse_phone_number("+8801712345678"),
        ("+1", "+8801712345678".to_string())
    );
    // Empty input defaults cleanly
    assert_eq!(parse_phone_number(""), ("+1", String::new()));
}

#[test]
fn validation_messages_are_human_friendly() {
    let bad_login = LoginInput {
        email: "not-an-email".to_string(),
        password: String::new(),
    };
    let rep = bad_login.validate().unwrap_err();
    let map = field_validation_errors(&rep);
    assert_eq!(
        map.get("email").map(String::as_str),
        Some("Enter a valid email address")
    );
    assert_eq!(
        map.get("password").map(String::as_str),
        Some("This field is required")
    );
    assert!(!first_validation_error(&rep).contains("not a valid email"));

    let short_pw = StaffSignupInput {
        first_name: "Jean".to_string(),
        last_name: "Gunnhildr".to_string(),
        email: "jean@acesoft.io".to_string(),
        phone: "+15551234567".to_string(),
        job_title: "Product Director".to_string(),
        invite_code: "K7Q2M9XWAB23".to_string(),
        password: "123".to_string(),
        confirm_password: "123".to_string(),
    };
    let pw_rep = short_pw.validate().unwrap_err();
    let pw_map = field_validation_errors(&pw_rep);
    assert_eq!(
        pw_map.get("password").map(String::as_str),
        Some("Password must be at least 6 characters")
    );

    let long_tag = TagCreateInput {
        name: "a".repeat(25),
        description: None,
        color: Some("#22469c".to_string()),
    };
    let tag_rep = long_tag.validate().unwrap_err();
    let tag_map = field_validation_errors(&tag_rep);
    assert_eq!(
        tag_map.get("name").map(String::as_str),
        Some("Must be 12 characters or fewer")
    );
}
