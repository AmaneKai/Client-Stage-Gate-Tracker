use crate::authz;
use crate::repo::{
    domain_to_api_method, domain_to_history_action, domain_to_issue_status,
    domain_to_ticket_status, entity_to_history_action, entity_to_ticket_status,
    is_unique_violation, to_fixed, to_utc,
};
use chrono::Utc;
use domain::{
    AppError, AppResult, ChildRollupInput, CommentDto, DeleteTicketMode, HistoryAction,
    HistoryEventDto, ImageDto, TagCreateInput, TagDto, TagUpdateInput, TicketActivityDto,
    TicketCreateInput, TicketRollupInput, TicketStatus, TicketUpdateInput, compute_actual_dates,
    derive_issue_status, first_validation_error, rollup_container_dates, rollup_workflow_dates,
    should_keep_link_on_delete,
};
use entity::{
    comments, history_event, images, issues, modules, phases, profiles, tags, ticket_assigned,
    ticket_tags, tickets, workflows,
};
use garde::Validate;
use sea_orm::{
    ActiveModelTrait, ActiveValue, ColumnTrait, ConnectionTrait, DatabaseConnection, EntityTrait,
    QueryFilter, QueryOrder, QuerySelect, TransactionTrait,
};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

/// Rolls up Module dates from its non-deleted Workflows, AND Phase dates from its non-deleted Modules (Bug Fix #3).
pub async fn rollup_module_and_phase<C: ConnectionTrait>(
    txn: &C,
    module_id: Uuid,
) -> AppResult<()> {
    let Some(module) = modules::Entity::find_by_id(module_id)
        .filter(modules::Column::IsDeleted.eq(false))
        .one(txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
    else {
        return Ok(());
    };
    let phase_id = module.phase_id;

    let sibling_wfs = workflows::Entity::find()
        .filter(workflows::Column::ModuleId.eq(module_id))
        .filter(workflows::Column::IsDeleted.eq(false))
        .all(txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let wf_inputs: Vec<ChildRollupInput> = sibling_wfs
        .iter()
        .map(|w| ChildRollupInput {
            plan_start_at: Some(to_utc(w.plan_start_at)),
            plan_end_at: Some(to_utc(w.plan_end_at)),
            actual_start_at: w.actual_start_at.map(to_utc),
            actual_end_at: w.actual_end_at.map(to_utc),
        })
        .collect();
    let mod_rollup = rollup_container_dates(&wf_inputs);

    let mut mam: modules::ActiveModel = module.into();
    if let Some(ps) = mod_rollup.plan_start_at {
        mam.plan_start_at = ActiveValue::Set(to_fixed(ps));
    }
    if let Some(pe) = mod_rollup.plan_end_at {
        mam.plan_end_at = ActiveValue::Set(to_fixed(pe));
    }
    mam.actual_start_at = ActiveValue::Set(mod_rollup.actual_start_at.map(to_fixed));
    mam.actual_end_at = ActiveValue::Set(mod_rollup.actual_end_at.map(to_fixed));
    mam.update(txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    rollup_phase_from_modules(txn, phase_id).await
}

pub async fn rollup_phase_from_modules<C: ConnectionTrait>(
    txn: &C,
    phase_id: Uuid,
) -> AppResult<()> {
    let Some(phase) = phases::Entity::find_by_id(phase_id)
        .filter(phases::Column::IsDeleted.eq(false))
        .one(txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
    else {
        return Ok(());
    };

    let sibling_mods = modules::Entity::find()
        .filter(modules::Column::PhaseId.eq(phase_id))
        .filter(modules::Column::IsDeleted.eq(false))
        .all(txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let mod_inputs: Vec<ChildRollupInput> = sibling_mods
        .iter()
        .map(|m| ChildRollupInput {
            plan_start_at: Some(to_utc(m.plan_start_at)),
            plan_end_at: Some(to_utc(m.plan_end_at)),
            actual_start_at: m.actual_start_at.map(to_utc),
            actual_end_at: m.actual_end_at.map(to_utc),
        })
        .collect();
    let phase_rollup = rollup_container_dates(&mod_inputs);

    let mut pam: phases::ActiveModel = phase.into();
    if let Some(ps) = phase_rollup.plan_start_at {
        pam.plan_start_at = ActiveValue::Set(to_fixed(ps));
    }
    if let Some(pe) = phase_rollup.plan_end_at {
        pam.plan_end_at = ActiveValue::Set(to_fixed(pe));
    }
    pam.actual_start_at = ActiveValue::Set(phase_rollup.actual_start_at.map(to_fixed));
    pam.actual_end_at = ActiveValue::Set(phase_rollup.actual_end_at.map(to_fixed));
    pam.update(txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    Ok(())
}

/// Rolls up `Tickets -> Workflows -> Modules -> Phases` atomically inside the caller's SeaORM transaction (Bug Fix #3).
pub async fn rollup_ticket_ancestors<C: ConnectionTrait>(
    txn: &C,
    workflow_id: Uuid,
) -> AppResult<()> {
    let Some(wf) = workflows::Entity::find_by_id(workflow_id)
        .filter(workflows::Column::IsDeleted.eq(false))
        .one(txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
    else {
        return Ok(());
    };
    let module_id = wf.module_id;

    let active_tickets = tickets::Entity::find()
        .filter(tickets::Column::WorkflowId.eq(workflow_id))
        .filter(tickets::Column::IsDeleted.eq(false))
        .all(txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let inputs: Vec<TicketRollupInput> = active_tickets
        .iter()
        .map(|t| TicketRollupInput {
            status: entity_to_ticket_status(&t.status),
            plan_start_at: t.plan_start_at.map(to_utc),
            plan_end_at: to_utc(t.plan_end_at),
            actual_start_at: t.actual_start_at.map(to_utc),
            actual_end_at: t.actual_end_at.map(to_utc),
        })
        .collect();
    let wf_rollup = rollup_workflow_dates(&inputs);

    let mut wam: workflows::ActiveModel = wf.into();
    if let Some(ps) = wf_rollup.plan_start_at {
        wam.plan_start_at = ActiveValue::Set(to_fixed(ps));
    }
    if let Some(pe) = wf_rollup.plan_end_at {
        wam.plan_end_at = ActiveValue::Set(to_fixed(pe));
    }
    wam.actual_start_at = ActiveValue::Set(wf_rollup.actual_start_at.map(to_fixed));
    wam.actual_end_at = ActiveValue::Set(wf_rollup.actual_end_at.map(to_fixed));
    wam.update(txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    rollup_module_and_phase(txn, module_id).await
}

async fn assert_issue_in_project<C: ConnectionTrait>(
    txn: &C,
    issue_id: Uuid,
    project_id: Uuid,
) -> AppResult<()> {
    let issue = issues::Entity::find_by_id(issue_id)
        .one(txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Issue not found.".into()))?;
    if issue.project_id != project_id {
        return Err(AppError::Forbidden(
            "This issue does not belong to this project.".into(),
        ));
    }
    Ok(())
}

async fn sync_issue_status<C: ConnectionTrait>(
    txn: &C,
    issue_id: Uuid,
    ticket_status: Option<TicketStatus>,
) -> AppResult<()> {
    let Some(issue) = issues::Entity::find_by_id(issue_id)
        .one(txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
    else {
        return Ok(());
    };
    let next_status = derive_issue_status(ticket_status);
    let mut iam: issues::ActiveModel = issue.into();
    iam.status = ActiveValue::Set(domain_to_issue_status(next_status));
    iam.update(txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    Ok(())
}

async fn log_history<C: ConnectionTrait>(
    txn: &C,
    ticket_id: Uuid,
    action: HistoryAction,
    performed_by: Uuid,
    target_profile_id: Option<Uuid>,
    details: Option<String>,
) -> AppResult<()> {
    history_event::ActiveModel {
        history_event_id: ActiveValue::NotSet,
        action: ActiveValue::Set(domain_to_history_action(action)),
        performed_at: ActiveValue::NotSet,
        ticket_id: ActiveValue::Set(ticket_id),
        target_profile_id: ActiveValue::Set(target_profile_id),
        performed_by: ActiveValue::Set(performed_by),
        details: ActiveValue::Set(details),
    }
    .insert(txn)
    .await
    .map_err(|e| AppError::Internal(e.to_string()))?;
    Ok(())
}

pub async fn create_ticket(
    db: &DatabaseConnection,
    supabase_url: &str,
    user_id: Uuid,
    input: TicketCreateInput,
) -> AppResult<Uuid> {
    let project_id = authz::resolve_workflow_project(db, input.workflow_id).await?;
    authz::assert_project_staff(db, project_id, user_id).await?;
    input
        .validate()
        .map_err(|e| AppError::Validation(first_validation_error(&e)))?;
    crate::crypto::validate_storage_image_urls(&input.image_urls, supabase_url)?;

    let txn = db
        .begin()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    if let Some(issue_id) = input.issue_id {
        assert_issue_in_project(&txn, issue_id, project_id).await?;
    }

    let created = tickets::ActiveModel {
        ticket_id: ActiveValue::NotSet,
        assignment_date: ActiveValue::NotSet,
        actual_end_at: ActiveValue::Set(None),
        plan_end_at: ActiveValue::Set(to_fixed(input.plan_end_at)),
        name: ActiveValue::Set(input.name.trim().to_string()),
        description: ActiveValue::Set(
            input
                .description
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from),
        ),
        status: ActiveValue::Set(entity::Status::Pending),
        workflow_id: ActiveValue::Set(input.workflow_id),
        is_deleted: ActiveValue::Set(false),
        deleted_at: ActiveValue::Set(None),
        watcher_id: ActiveValue::Set(input.watcher_id),
        api_route: ActiveValue::Set(
            input
                .api_route
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from),
        ),
        api_method: ActiveValue::Set(input.api_method.map(domain_to_api_method)),
        plan_start_at: ActiveValue::Set(input.plan_start_at.map(to_fixed)),
        actual_start_at: ActiveValue::Set(None),
        parent_id: ActiveValue::Set(None),
        issue_id: ActiveValue::Set(input.issue_id),
    }
    .insert(&txn)
    .await
    .map_err(|e| {
        if is_unique_violation(&e) {
            AppError::Conflict("This issue is already linked to another ticket.".into())
        } else {
            AppError::Internal(format!("Unable to create ticket: {e}"))
        }
    })?;

    for pid in input.assignee_ids.iter().copied() {
        let _ = ticket_assigned::ActiveModel {
            ticket_id: ActiveValue::Set(created.ticket_id),
            profile_id: ActiveValue::Set(pid),
            assigned_date: ActiveValue::NotSet,
        }
        .insert(&txn)
        .await;
    }

    for tid in input.tag_ids.iter().copied() {
        let _ = ticket_tags::ActiveModel {
            ticket_id: ActiveValue::Set(created.ticket_id),
            tag_id: ActiveValue::Set(tid),
        }
        .insert(&txn)
        .await;
    }

    for url in input.image_urls {
        images::ActiveModel {
            image_id: ActiveValue::NotSet,
            image_src: ActiveValue::Set(url),
            parent_type: ActiveValue::Set(entity::ImageParentType::Ticket),
            parent_id: ActiveValue::Set(created.ticket_id),
            is_deleted: ActiveValue::Set(false),
            deleted_at: ActiveValue::Set(None),
        }
        .insert(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    }

    if let Some(issue_id) = input.issue_id {
        sync_issue_status(&txn, issue_id, Some(TicketStatus::Pending)).await?;
    }

    log_history(
        &txn,
        created.ticket_id,
        HistoryAction::Created,
        user_id,
        None,
        Some(json!({ "ticket_name": created.name }).to_string()),
    )
    .await?;

    rollup_ticket_ancestors(&txn, input.workflow_id).await?;

    txn.commit()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    Ok(created.ticket_id)
}

pub async fn update_ticket(
    db: &DatabaseConnection,
    user_id: Uuid,
    input: TicketUpdateInput,
) -> AppResult<()> {
    let project_id = authz::resolve_ticket_project(db, input.ticket_id).await?;
    authz::assert_project_staff(db, project_id, user_id).await?;
    input
        .validate()
        .map_err(|e| AppError::Validation(first_validation_error(&e)))?;

    let txn = db
        .begin()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let existing = tickets::Entity::find_by_id(input.ticket_id)
        .filter(tickets::Column::IsDeleted.eq(false))
        .one(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Ticket not found.".into()))?;

    if let Some(new_issue) = input.issue_id
        && existing.issue_id != Some(new_issue)
    {
        assert_issue_in_project(&txn, new_issue, project_id).await?;
    }

    let old_status = entity_to_ticket_status(&existing.status);
    let old_name = existing.name.clone();
    let old_watcher = existing.watcher_id;
    let old_issue = existing.issue_id;
    let workflow_id = existing.workflow_id;

    let now = Utc::now();
    let patch = compute_actual_dates(old_status, input.status, now);

    let new_name = input.name.trim().to_string();
    let mut am: tickets::ActiveModel = existing.into();
    am.name = ActiveValue::Set(new_name.clone());
    am.description = ActiveValue::Set(
        input
            .description
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from),
    );
    am.status = ActiveValue::Set(domain_to_ticket_status(input.status));
    am.watcher_id = ActiveValue::Set(input.watcher_id);
    // Bug Fix #5: explicitly allow clearing optional plan_start_at back to None
    am.plan_start_at = ActiveValue::Set(input.plan_start_at.map(to_fixed));
    am.plan_end_at = ActiveValue::Set(to_fixed(input.plan_end_at));
    am.api_method = ActiveValue::Set(input.api_method.map(domain_to_api_method));
    am.api_route = ActiveValue::Set(
        input
            .api_route
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from),
    );
    am.issue_id = ActiveValue::Set(input.issue_id);

    if let Some(opt_start) = patch.actual_start_at {
        am.actual_start_at = ActiveValue::Set(opt_start.map(to_fixed));
    }
    if let Some(opt_end) = patch.actual_end_at {
        am.actual_end_at = ActiveValue::Set(opt_end.map(to_fixed));
    }

    am.update(&txn).await.map_err(|e| {
        if is_unique_violation(&e) {
            AppError::Conflict("This issue is already linked to another ticket.".into())
        } else {
            AppError::Internal(format!("Failed to save ticket: {e}"))
        }
    })?;

    // Diff assignees
    let existing_assigned = ticket_assigned::Entity::find()
        .filter(ticket_assigned::Column::TicketId.eq(input.ticket_id))
        .all(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let old_set: HashSet<Uuid> = existing_assigned.iter().map(|a| a.profile_id).collect();
    let new_set: HashSet<Uuid> = input.assignee_ids.iter().copied().collect();

    for removed in old_set.difference(&new_set) {
        ticket_assigned::Entity::delete_many()
            .filter(ticket_assigned::Column::TicketId.eq(input.ticket_id))
            .filter(ticket_assigned::Column::ProfileId.eq(*removed))
            .exec(&txn)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
        log_history(
            &txn,
            input.ticket_id,
            HistoryAction::Unassigned,
            user_id,
            Some(*removed),
            None,
        )
        .await?;
    }
    for added in new_set.difference(&old_set) {
        let _ = ticket_assigned::ActiveModel {
            ticket_id: ActiveValue::Set(input.ticket_id),
            profile_id: ActiveValue::Set(*added),
            assigned_date: ActiveValue::NotSet,
        }
        .insert(&txn)
        .await;
        log_history(
            &txn,
            input.ticket_id,
            HistoryAction::Assigned,
            user_id,
            Some(*added),
            None,
        )
        .await?;
    }

    // Replace tags
    ticket_tags::Entity::delete_many()
        .filter(ticket_tags::Column::TicketId.eq(input.ticket_id))
        .exec(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    for tid in input.tag_ids.iter().copied() {
        let _ = ticket_tags::ActiveModel {
            ticket_id: ActiveValue::Set(input.ticket_id),
            tag_id: ActiveValue::Set(tid),
        }
        .insert(&txn)
        .await;
    }

    // History events for rename, status, watcher
    if old_name != new_name {
        log_history(
            &txn,
            input.ticket_id,
            HistoryAction::Renamed,
            user_id,
            None,
            Some(json!({ "from": old_name, "to": new_name }).to_string()),
        )
        .await?;
    }
    if old_status != input.status {
        if input.status == TicketStatus::Finished {
            log_history(
                &txn,
                input.ticket_id,
                HistoryAction::Finished,
                user_id,
                None,
                Some(json!({ "from": old_status.as_str() }).to_string()),
            )
            .await?;
        } else {
            log_history(
                &txn,
                input.ticket_id,
                HistoryAction::UpdatedStatus,
                user_id,
                None,
                Some(
                    json!({ "from": old_status.as_str(), "to": input.status.as_str() }).to_string(),
                ),
            )
            .await?;
        }
    }
    if old_watcher != input.watcher_id {
        log_history(
            &txn,
            input.ticket_id,
            HistoryAction::WatcherChanged,
            user_id,
            input.watcher_id.or(old_watcher),
            Some(json!({ "from": old_watcher, "to": input.watcher_id }).to_string()),
        )
        .await?;
    }

    // Sync linked issue statuses
    if old_issue != input.issue_id
        && let Some(prev) = old_issue
    {
        sync_issue_status(&txn, prev, None).await?;
    }
    if let Some(curr) = input.issue_id {
        sync_issue_status(&txn, curr, Some(input.status)).await?;
    }

    rollup_ticket_ancestors(&txn, workflow_id).await?;

    txn.commit()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))
}

pub async fn update_ticket_status(
    db: &DatabaseConnection,
    user_id: Uuid,
    ticket_id: Uuid,
    new_status: TicketStatus,
) -> AppResult<()> {
    let project_id = authz::resolve_ticket_project(db, ticket_id).await?;
    authz::assert_project_staff(db, project_id, user_id).await?;

    let txn = db
        .begin()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let existing = tickets::Entity::find_by_id(ticket_id)
        .filter(tickets::Column::IsDeleted.eq(false))
        .one(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Ticket not found.".into()))?;

    let old_status = entity_to_ticket_status(&existing.status);
    if old_status == new_status {
        return Ok(());
    }

    let workflow_id = existing.workflow_id;
    let issue_id = existing.issue_id;
    let patch = compute_actual_dates(old_status, new_status, Utc::now());

    let mut am: tickets::ActiveModel = existing.into();
    am.status = ActiveValue::Set(domain_to_ticket_status(new_status));
    if let Some(opt_start) = patch.actual_start_at {
        am.actual_start_at = ActiveValue::Set(opt_start.map(to_fixed));
    }
    if let Some(opt_end) = patch.actual_end_at {
        am.actual_end_at = ActiveValue::Set(opt_end.map(to_fixed));
    }
    am.update(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    if new_status == TicketStatus::Finished {
        log_history(
            &txn,
            ticket_id,
            HistoryAction::Finished,
            user_id,
            None,
            Some(json!({ "from": old_status.as_str() }).to_string()),
        )
        .await?;
    } else {
        log_history(
            &txn,
            ticket_id,
            HistoryAction::UpdatedStatus,
            user_id,
            None,
            Some(json!({ "from": old_status.as_str(), "to": new_status.as_str() }).to_string()),
        )
        .await?;
    }

    if let Some(iid) = issue_id {
        sync_issue_status(&txn, iid, Some(new_status)).await?;
    }

    rollup_ticket_ancestors(&txn, workflow_id).await?;

    txn.commit()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))
}

/// Atomic soft-delete of a ticket (Bug Fix #3: wrapped in a single SeaORM transaction with issue release + rollup).
pub async fn delete_ticket(
    db: &DatabaseConnection,
    user_id: Uuid,
    ticket_id: Uuid,
    mode: DeleteTicketMode,
) -> AppResult<()> {
    let project_id = authz::resolve_ticket_project(db, ticket_id).await?;
    authz::assert_project_staff(db, project_id, user_id).await?;

    let txn = db
        .begin()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let root = tickets::Entity::find_by_id(ticket_id)
        .filter(tickets::Column::IsDeleted.eq(false))
        .one(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Ticket not found.".into()))?;

    let workflow_id = root.workflow_id;
    let now_fixed = to_fixed(Utc::now());

    let children = tickets::Entity::find()
        .filter(tickets::Column::ParentId.eq(ticket_id))
        .filter(tickets::Column::IsDeleted.eq(false))
        .all(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    match mode {
        DeleteTicketMode::Promote => {
            for child in children {
                let mut cam: tickets::ActiveModel = child.into();
                cam.parent_id = ActiveValue::Set(None);
                cam.update(&txn)
                    .await
                    .map_err(|e| AppError::Internal(e.to_string()))?;
            }
        }
        DeleteTicketMode::Cascade => {
            for child in children {
                let status = entity_to_ticket_status(&child.status);
                let keep_link = should_keep_link_on_delete(status);
                let child_issue = child.issue_id;
                let child_id = child.ticket_id;
                let child_name = child.name.clone();

                let mut cam: tickets::ActiveModel = child.into();
                cam.is_deleted = ActiveValue::Set(true);
                cam.deleted_at = ActiveValue::Set(Some(now_fixed));
                if !keep_link {
                    cam.issue_id = ActiveValue::Set(None);
                }
                cam.update(&txn)
                    .await
                    .map_err(|e| AppError::Internal(e.to_string()))?;

                if !keep_link && let Some(iid) = child_issue {
                    sync_issue_status(&txn, iid, None).await?;
                }
                log_history(
                    &txn,
                    child_id,
                    HistoryAction::Delete,
                    user_id,
                    None,
                    Some(json!({ "ticket_name": child_name }).to_string()),
                )
                .await?;
            }
        }
    }

    let root_status = entity_to_ticket_status(&root.status);
    let keep_root_link = should_keep_link_on_delete(root_status);
    let root_issue = root.issue_id;
    let root_name = root.name.clone();

    let mut ram: tickets::ActiveModel = root.into();
    ram.is_deleted = ActiveValue::Set(true);
    ram.deleted_at = ActiveValue::Set(Some(now_fixed));
    if !keep_root_link {
        ram.issue_id = ActiveValue::Set(None);
    }
    ram.update(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    if !keep_root_link && let Some(iid) = root_issue {
        sync_issue_status(&txn, iid, None).await?;
    }

    log_history(
        &txn,
        ticket_id,
        HistoryAction::Delete,
        user_id,
        None,
        Some(json!({ "ticket_name": root_name }).to_string()),
    )
    .await?;

    rollup_ticket_ancestors(&txn, workflow_id).await?;

    txn.commit()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))
}

pub async fn update_ticket_parent(
    db: &DatabaseConnection,
    user_id: Uuid,
    ticket_id: Uuid,
    parent_id: Option<Uuid>,
) -> AppResult<()> {
    let project_id = authz::resolve_ticket_project(db, ticket_id).await?;
    authz::assert_project_staff(db, project_id, user_id).await?;

    if parent_id == Some(ticket_id) {
        return Err(AppError::BadRequest(
            "A ticket cannot be its own subtask.".into(),
        ));
    }

    let ticket = tickets::Entity::find_by_id(ticket_id)
        .filter(tickets::Column::IsDeleted.eq(false))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Ticket not found.".into()))?;

    if let Some(pid) = parent_id {
        let parent = tickets::Entity::find_by_id(pid)
            .filter(tickets::Column::IsDeleted.eq(false))
            .one(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
            .ok_or_else(|| AppError::NotFound("Parent ticket not found.".into()))?;

        if parent.workflow_id != ticket.workflow_id {
            return Err(AppError::BadRequest(
                "Parent ticket must belong to the same workflow.".into(),
            ));
        }

        if parent.parent_id.is_some() {
            return Err(AppError::BadRequest(
                "Subtasks cannot be nested under another subtask.".into(),
            ));
        }

        let has_children = tickets::Entity::find()
            .filter(tickets::Column::ParentId.eq(ticket_id))
            .filter(tickets::Column::IsDeleted.eq(false))
            .one(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
            .is_some();

        if has_children {
            return Err(AppError::BadRequest(
                "A ticket that already has subtasks cannot become a subtask.".into(),
            ));
        }
    }

    let mut am: tickets::ActiveModel = ticket.into();
    am.parent_id = ActiveValue::Set(parent_id);
    am.update(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    Ok(())
}

pub async fn get_ticket_activity(
    db: &DatabaseConnection,
    user_id: Uuid,
    ticket_id: Uuid,
) -> AppResult<TicketActivityDto> {
    let project_id = authz::resolve_ticket_project(db, ticket_id).await?;
    authz::assert_project_access(db, project_id, user_id).await?;

    let ticket_images = images::Entity::find()
        .filter(images::Column::ParentType.eq(entity::ImageParentType::Ticket))
        .filter(images::Column::ParentId.eq(ticket_id))
        .filter(images::Column::IsDeleted.eq(false))
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let comment_rows = comments::Entity::find()
        .filter(comments::Column::ParentType.eq(entity::CommentParentType::TicketComment))
        .filter(comments::Column::ParentId.eq(ticket_id))
        .filter(comments::Column::IsDeleted.eq(false))
        .order_by_asc(comments::Column::CreationDate)
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let history_rows = history_event::Entity::find()
        .filter(history_event::Column::TicketId.eq(ticket_id))
        .order_by_asc(history_event::Column::PerformedAt)
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let comment_ids: Vec<Uuid> = comment_rows.iter().map(|c| c.comment_id).collect();
    let comment_images = if comment_ids.is_empty() {
        vec![]
    } else {
        images::Entity::find()
            .filter(images::Column::ParentType.eq(entity::ImageParentType::TicketComment))
            .filter(images::Column::ParentId.is_in(comment_ids))
            .filter(images::Column::IsDeleted.eq(false))
            .all(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    };

    let mut imgs_by_comment: HashMap<Uuid, Vec<ImageDto>> = HashMap::new();
    for img in comment_images {
        imgs_by_comment
            .entry(img.parent_id)
            .or_default()
            .push(ImageDto {
                image_id: img.image_id,
                image_src: img.image_src,
            });
    }

    let mut pids: Vec<Uuid> = comment_rows.iter().map(|c| c.profile_id).collect();
    for h in &history_rows {
        pids.push(h.performed_by);
        if let Some(tp) = h.target_profile_id {
            pids.push(tp);
        }
    }
    pids.sort();
    pids.dedup();

    let profs = if pids.is_empty() {
        vec![]
    } else {
        profiles::Entity::find()
            .filter(profiles::Column::ProfileId.is_in(pids))
            .all(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    };
    let name_map: HashMap<Uuid, String> = profs
        .into_iter()
        .map(|p| {
            (
                p.profile_id,
                format!("{} {}", p.first_name, p.last_name)
                    .trim()
                    .to_string(),
            )
        })
        .collect();

    Ok(TicketActivityDto {
        images: ticket_images
            .into_iter()
            .map(|i| ImageDto {
                image_id: i.image_id,
                image_src: i.image_src,
            })
            .collect(),
        comments: comment_rows
            .into_iter()
            .map(|c| CommentDto {
                comment_id: c.comment_id,
                creation_date: to_utc(c.creation_date),
                profile_id: c.profile_id,
                author_name: name_map
                    .get(&c.profile_id)
                    .cloned()
                    .unwrap_or_else(|| "Unknown".to_string()),
                description: c.description,
                images: imgs_by_comment.remove(&c.comment_id).unwrap_or_default(),
            })
            .collect(),
        history: history_rows
            .into_iter()
            .map(|h| HistoryEventDto {
                history_event_id: h.history_event_id,
                action: entity_to_history_action(&h.action),
                performed_at: to_utc(h.performed_at),
                performed_by: h.performed_by,
                performer_name: name_map
                    .get(&h.performed_by)
                    .cloned()
                    .unwrap_or_else(|| "Unknown".to_string()),
                target_profile_id: h.target_profile_id,
                target_name: h
                    .target_profile_id
                    .and_then(|id| name_map.get(&id).cloned()),
                details: h.details,
            })
            .collect(),
    })
}

pub async fn create_ticket_comment(
    db: &DatabaseConnection,
    supabase_url: &str,
    user_id: Uuid,
    ticket_id: Uuid,
    description: &str,
    image_urls: Vec<String>,
) -> AppResult<Uuid> {
    let project_id = authz::resolve_ticket_project(db, ticket_id).await?;
    authz::assert_project_access(db, project_id, user_id).await?;

    let text = description.trim();
    if text.is_empty() {
        return Err(AppError::Validation("Comment cannot be empty".into()));
    }
    crate::crypto::validate_storage_image_urls(&image_urls, supabase_url)?;

    let txn = db
        .begin()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let created = comments::ActiveModel {
        comment_id: ActiveValue::NotSet,
        creation_date: ActiveValue::NotSet,
        profile_id: ActiveValue::Set(user_id),
        description: ActiveValue::Set(text.to_string()),
        parent_type: ActiveValue::Set(entity::CommentParentType::TicketComment),
        parent_id: ActiveValue::Set(ticket_id),
        is_deleted: ActiveValue::Set(false),
        deleted_at: ActiveValue::Set(None),
    }
    .insert(&txn)
    .await
    .map_err(|e| AppError::Internal(e.to_string()))?;

    for url in image_urls {
        images::ActiveModel {
            image_id: ActiveValue::NotSet,
            image_src: ActiveValue::Set(url),
            parent_type: ActiveValue::Set(entity::ImageParentType::TicketComment),
            parent_id: ActiveValue::Set(created.comment_id),
            is_deleted: ActiveValue::Set(false),
            deleted_at: ActiveValue::Set(None),
        }
        .insert(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    }

    log_history(
        &txn,
        ticket_id,
        HistoryAction::CommentAdded,
        user_id,
        None,
        None,
    )
    .await?;

    txn.commit()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    Ok(created.comment_id)
}

// ── Tags ──────────────────────────────────────────────────────────────────────

pub async fn list_tags(db: &DatabaseConnection, _user_id: Uuid) -> AppResult<Vec<TagDto>> {
    let mut rows = tags::Entity::find()
        .filter(tags::Column::IsDeleted.eq(false))
        .order_by_asc(tags::Column::Name)
        .limit(100)
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    // Protected tags sorted first, then alphabetical case-insensitive
    rows.sort_by(|a, b| {
        b.is_protected
            .cmp(&a.is_protected)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    Ok(rows
        .into_iter()
        .map(|t| TagDto {
            tag_id: t.tag_id,
            name: t.name,
            description: t.description,
            color: t.color,
            is_protected: t.is_protected,
        })
        .collect())
}

pub async fn create_tag(
    db: &DatabaseConnection,
    user_id: Uuid,
    input: TagCreateInput,
) -> AppResult<TagDto> {
    authz::assert_staff(db, user_id).await?;
    input
        .validate()
        .map_err(|e| AppError::Validation(first_validation_error(&e)))?;

    let created = tags::ActiveModel {
        tag_id: ActiveValue::NotSet,
        name: ActiveValue::Set(input.name.trim().to_string()),
        description: ActiveValue::Set(
            input
                .description
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from),
        ),
        color: ActiveValue::Set(input.color.or_else(|| Some("#3B82F6".to_string()))),
        is_deleted: ActiveValue::Set(false),
        deleted_at: ActiveValue::Set(None),
        is_protected: ActiveValue::Set(false),
    }
    .insert(db)
    .await
    .map_err(|e| {
        if is_unique_violation(&e) {
            AppError::Conflict("A tag with this name already exists.".into())
        } else {
            AppError::Internal(format!("Failed to create tag: {e}"))
        }
    })?;

    Ok(TagDto {
        tag_id: created.tag_id,
        name: created.name,
        description: created.description,
        color: created.color,
        is_protected: created.is_protected,
    })
}

pub async fn update_tag(
    db: &DatabaseConnection,
    user_id: Uuid,
    input: TagUpdateInput,
) -> AppResult<TagDto> {
    authz::assert_staff(db, user_id).await?;
    input
        .validate()
        .map_err(|e| AppError::Validation(first_validation_error(&e)))?;

    let existing = tags::Entity::find_by_id(input.tag_id)
        .filter(tags::Column::IsDeleted.eq(false))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Tag not found.".into()))?;

    let mut am: tags::ActiveModel = existing.into();
    am.name = ActiveValue::Set(input.name.trim().to_string());
    am.description = ActiveValue::Set(
        input
            .description
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from),
    );
    if let Some(c) = input.color {
        am.color = ActiveValue::Set(Some(c));
    }

    let updated = am.update(db).await.map_err(|e| {
        if is_unique_violation(&e) {
            AppError::Conflict("A tag with this name already exists.".into())
        } else {
            AppError::Internal(e.to_string())
        }
    })?;

    Ok(TagDto {
        tag_id: updated.tag_id,
        name: updated.name,
        description: updated.description,
        color: updated.color,
        is_protected: updated.is_protected,
    })
}

pub async fn soft_delete_tag(
    db: &DatabaseConnection,
    user_id: Uuid,
    tag_id: Uuid,
) -> AppResult<()> {
    authz::assert_staff(db, user_id).await?;

    let existing = tags::Entity::find_by_id(tag_id)
        .filter(tags::Column::IsDeleted.eq(false))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Tag not found.".into()))?;

    if existing.is_protected {
        return Err(AppError::Forbidden(
            "Protected tags cannot be deleted.".into(),
        ));
    }

    let mut am: tags::ActiveModel = existing.into();
    am.is_deleted = ActiveValue::Set(true);
    am.deleted_at = ActiveValue::Set(Some(to_fixed(Utc::now())));
    am.update(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    Ok(())
}
