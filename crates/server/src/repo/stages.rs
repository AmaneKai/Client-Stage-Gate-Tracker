use crate::authz;
use crate::repo::{
    domain_to_project_status, entity_to_api_method, entity_to_ticket_status,
    tickets::{rollup_module_and_phase, rollup_phase_from_modules},
    to_fixed, to_utc,
};
use chrono::Utc;
use domain::{
    AppError, AppResult, GanttRowDto, ModuleCreateInput, ModuleNodeDto, ModuleUpdateInput,
    PhaseCreateInput, PhaseNodeDto, PhaseUpdateInput, ProjectGanttDto, ProjectStatus,
    ReorderOutcome, SortableSibling, StageCreateInput, StageTreeDto, StageUpdateInput, TagDto,
    TicketAssigneeDto, TicketDto, WorkflowContextDto, WorkflowCreateInput, WorkflowNodeDto,
    WorkflowUpdateInput, compute_project_status, first_validation_error, generate_key_between,
    next_stage_number, reorder_by_sort_key, should_keep_link_on_delete,
};
use entity::{
    contracts, gates, issues, modules, phases, profiles, projects, role_assignments, stages, tags,
    ticket_assigned, ticket_tags, tickets, workflows,
};
use garde::Validate;
use sea_orm::sea_query::Expr;
use sea_orm::{
    ActiveModelTrait, ActiveValue, ColumnTrait, ConnectionTrait, DatabaseConnection, EntityTrait,
    QueryFilter, QueryOrder, TransactionTrait,
};
use std::collections::HashMap;
use uuid::Uuid;

fn cmp_sort_key_then_plan_start(
    a_key: &Option<String>,
    a_start: &chrono::DateTime<chrono::FixedOffset>,
    b_key: &Option<String>,
    b_start: &chrono::DateTime<chrono::FixedOffset>,
) -> std::cmp::Ordering {
    match (a_key, b_key) {
        (Some(ka), Some(kb)) => ka.cmp(kb).then_with(|| a_start.cmp(b_start)),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => a_start.cmp(b_start),
    }
}

async fn sync_project_completion_status<C: ConnectionTrait>(
    txn: &C,
    project_id: Uuid,
    now: chrono::DateTime<Utc>,
) -> AppResult<()> {
    let Some(proj) = projects::Entity::find_by_id(project_id)
        .filter(projects::Column::IsDeleted.eq(false))
        .one(txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
    else {
        return Ok(());
    };

    let contract_signed = contracts::Entity::find()
        .filter(contracts::Column::ProjectId.eq(project_id))
        .filter(contracts::Column::IsDeleted.eq(false))
        .one(txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .is_some_and(|c| c.client_signature.is_some() && c.project_owner_signature.is_some());

    let active_stages = stages::Entity::find()
        .filter(stages::Column::ProjectId.eq(project_id))
        .filter(stages::Column::IsDeleted.eq(false))
        .all(txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let total_stages = active_stages.len();
    let finished_stages = active_stages
        .iter()
        .filter(|s| s.actual_end_at.is_some())
        .count();

    let next_status = compute_project_status(contract_signed, total_stages, finished_stages);
    let next_entity_status = domain_to_project_status(next_status);
    let next_actual_end = match next_status {
        ProjectStatus::Completed => proj.actual_end_at.or_else(|| Some(to_fixed(now))),
        ProjectStatus::Active | ProjectStatus::Pending => None,
    };

    if proj.status != next_entity_status || proj.actual_end_at != next_actual_end {
        let mut pam: projects::ActiveModel = proj.into();
        pam.status = ActiveValue::Set(next_entity_status);
        pam.actual_end_at = ActiveValue::Set(next_actual_end);
        pam.update(txn)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
    }

    Ok(())
}

/// Shared helper: soft-deletes all non-deleted tickets under `workflow_ids` AND releases
/// `issue_id` links for non-FINISHED tickets, setting those Issues back to UNLINKED atomically (Bug Fix #3).
pub async fn soft_delete_workflow_subtree<C: ConnectionTrait>(
    txn: &C,
    workflow_ids: &[Uuid],
    now: chrono::DateTime<Utc>,
) -> AppResult<()> {
    if workflow_ids.is_empty() {
        return Ok(());
    }
    let now_fixed = to_fixed(now);

    let active_tickets = tickets::Entity::find()
        .filter(tickets::Column::WorkflowId.is_in(workflow_ids.to_vec()))
        .filter(tickets::Column::IsDeleted.eq(false))
        .all(txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let mut released_issue_ids = Vec::new();
    for t in active_tickets {
        let status = entity_to_ticket_status(&t.status);
        let keep_link = should_keep_link_on_delete(status);
        let mut am: tickets::ActiveModel = t.clone().into();
        am.is_deleted = ActiveValue::Set(true);
        am.deleted_at = ActiveValue::Set(Some(now_fixed));
        if !keep_link && let Some(issue_id) = t.issue_id {
            released_issue_ids.push(issue_id);
            am.issue_id = ActiveValue::Set(None);
        }
        am.update(txn)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
    }

    if !released_issue_ids.is_empty() {
        issues::Entity::update_many()
            .col_expr(
                issues::Column::Status,
                Expr::value(entity::IssueStatus::Unlinked),
            )
            .filter(issues::Column::IssueId.is_in(released_issue_ids))
            .exec(txn)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
    }

    workflows::Entity::update_many()
        .col_expr(workflows::Column::IsDeleted, Expr::value(true))
        .col_expr(workflows::Column::DeletedAt, Expr::value(Some(now_fixed)))
        .col_expr(workflows::Column::Number, Expr::value(Option::<i32>::None))
        .filter(workflows::Column::WorkflowId.is_in(workflow_ids.to_vec()))
        .exec(txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    Ok(())
}

// ── Stages ────────────────────────────────────────────────────────────────────

pub async fn create_stage(
    db: &DatabaseConnection,
    user_id: Uuid,
    input: StageCreateInput,
) -> AppResult<Uuid> {
    authz::assert_project_staff(db, input.project_id, user_id).await?;
    input
        .validate()
        .map_err(|e| AppError::Validation(first_validation_error(&e)))?;

    let txn = db
        .begin()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let existing = stages::Entity::find()
        .filter(stages::Column::ProjectId.eq(input.project_id))
        .filter(stages::Column::IsDeleted.eq(false))
        .all(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let nums: Vec<Option<i32>> = existing.iter().map(|s| s.number).collect();
    let number = next_stage_number(&nums);
    let desc = input.description.trim();

    let stage = stages::ActiveModel {
        stage_id: ActiveValue::NotSet,
        number: ActiveValue::Set(Some(number)),
        actual_end_at: ActiveValue::Set(None),
        name: ActiveValue::Set(input.name.trim().to_string()),
        project_id: ActiveValue::Set(input.project_id),
        is_deleted: ActiveValue::Set(false),
        deleted_at: ActiveValue::Set(None),
        description: ActiveValue::Set(if desc.is_empty() {
            None
        } else {
            Some(desc.to_string())
        }),
        plan_start_at: ActiveValue::Set(to_fixed(input.plan_start)),
        plan_end_at: ActiveValue::Set(to_fixed(input.plan_end)),
        actual_start_at: ActiveValue::Set(None),
    }
    .insert(&txn)
    .await
    .map_err(|e| AppError::Internal(format!("Failed to create stage: {e}")))?;

    // Auto-create Gate #1 (PENDING)
    gates::ActiveModel {
        gate_id: ActiveValue::NotSet,
        number: ActiveValue::Set(Some(1)),
        stage_id: ActiveValue::Set(stage.stage_id),
        status: ActiveValue::Set(entity::GateStatus::Pending),
        comment_id: ActiveValue::Set(None),
    }
    .insert(&txn)
    .await
    .map_err(|e| AppError::Internal(format!("Failed to create stage gate: {e}")))?;

    sync_project_completion_status(&txn, input.project_id, Utc::now()).await?;

    txn.commit()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    Ok(stage.stage_id)
}

pub async fn update_stage(
    db: &DatabaseConnection,
    user_id: Uuid,
    input: StageUpdateInput,
) -> AppResult<()> {
    let project_id = authz::resolve_stage_project(db, input.stage_id).await?;
    authz::assert_project_staff(db, project_id, user_id).await?;
    input
        .validate()
        .map_err(|e| AppError::Validation(first_validation_error(&e)))?;

    let stage = stages::Entity::find_by_id(input.stage_id)
        .filter(stages::Column::IsDeleted.eq(false))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Stage not found.".into()))?;

    let desc = input.description.trim();
    let mut am: stages::ActiveModel = stage.into();
    am.name = ActiveValue::Set(input.name.trim().to_string());
    am.description = ActiveValue::Set(if desc.is_empty() {
        None
    } else {
        Some(desc.to_string())
    });
    am.plan_start_at = ActiveValue::Set(to_fixed(input.plan_start));
    am.plan_end_at = ActiveValue::Set(to_fixed(input.plan_end));
    am.update(db)
        .await
        .map_err(|e| AppError::Internal(format!("Failed to update stage details: {e}")))?;
    Ok(())
}

pub async fn cascade_soft_delete_stage(
    db: &DatabaseConnection,
    user_id: Uuid,
    stage_id: Uuid,
) -> AppResult<()> {
    let project_id = authz::resolve_stage_project(db, stage_id).await?;
    authz::assert_project_staff(db, project_id, user_id).await?;

    let txn = db
        .begin()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let stage = stages::Entity::find_by_id(stage_id)
        .filter(stages::Column::IsDeleted.eq(false))
        .one(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Stage not found.".into()))?;

    let deleted_num = stage.number;
    let now = Utc::now();
    let now_fixed = to_fixed(now);

    let phase_rows = phases::Entity::find()
        .filter(phases::Column::StageId.eq(stage_id))
        .filter(phases::Column::IsDeleted.eq(false))
        .all(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let phase_ids: Vec<Uuid> = phase_rows.iter().map(|p| p.phase_id).collect();

    let module_rows = if phase_ids.is_empty() {
        vec![]
    } else {
        modules::Entity::find()
            .filter(modules::Column::PhaseId.is_in(phase_ids.clone()))
            .filter(modules::Column::IsDeleted.eq(false))
            .all(&txn)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    };
    let module_ids: Vec<Uuid> = module_rows.iter().map(|m| m.module_id).collect();

    let wf_rows = if module_ids.is_empty() {
        vec![]
    } else {
        workflows::Entity::find()
            .filter(workflows::Column::ModuleId.is_in(module_ids.clone()))
            .filter(workflows::Column::IsDeleted.eq(false))
            .all(&txn)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    };
    let wf_ids: Vec<Uuid> = wf_rows.iter().map(|w| w.workflow_id).collect();

    soft_delete_workflow_subtree(&txn, &wf_ids, now).await?;

    if !module_ids.is_empty() {
        modules::Entity::update_many()
            .col_expr(modules::Column::IsDeleted, Expr::value(true))
            .col_expr(modules::Column::DeletedAt, Expr::value(Some(now_fixed)))
            .filter(modules::Column::ModuleId.is_in(module_ids))
            .exec(&txn)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
    }

    if !phase_ids.is_empty() {
        phases::Entity::update_many()
            .col_expr(phases::Column::IsDeleted, Expr::value(true))
            .col_expr(phases::Column::DeletedAt, Expr::value(Some(now_fixed)))
            .col_expr(phases::Column::Number, Expr::value(Option::<i32>::None))
            .filter(phases::Column::PhaseId.is_in(phase_ids))
            .exec(&txn)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
    }

    let mut sam: stages::ActiveModel = stage.into();
    sam.is_deleted = ActiveValue::Set(true);
    sam.deleted_at = ActiveValue::Set(Some(now_fixed));
    sam.number = ActiveValue::Set(None);
    sam.update(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    if let Some(num) = deleted_num {
        let higher_stages = stages::Entity::find()
            .filter(stages::Column::ProjectId.eq(project_id))
            .filter(stages::Column::IsDeleted.eq(false))
            .filter(stages::Column::Number.gt(num))
            .order_by_asc(stages::Column::Number)
            .all(&txn)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;

        for hs in higher_stages {
            if let Some(n) = hs.number {
                let mut am: stages::ActiveModel = hs.into();
                am.number = ActiveValue::Set(Some(n - 1));
                am.update(&txn)
                    .await
                    .map_err(|e| AppError::Internal(e.to_string()))?;
            }
        }
    }

    sync_project_completion_status(&txn, project_id, now).await?;

    txn.commit()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))
}

pub async fn get_stage_tree(
    db: &DatabaseConnection,
    user_id: Uuid,
    stage_id: Uuid,
) -> AppResult<StageTreeDto> {
    let project_id = authz::resolve_stage_project(db, stage_id).await?;
    authz::assert_project_access(db, project_id, user_id).await?;

    let stage = stages::Entity::find_by_id(stage_id)
        .filter(stages::Column::IsDeleted.eq(false))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Stage not found.".into()))?;

    let project = projects::Entity::find_by_id(project_id)
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let mut phase_rows = phases::Entity::find()
        .filter(phases::Column::StageId.eq(stage_id))
        .filter(phases::Column::IsDeleted.eq(false))
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    phase_rows.sort_by(|a, b| {
        cmp_sort_key_then_plan_start(&a.sort_key, &a.plan_start_at, &b.sort_key, &b.plan_start_at)
    });

    let phase_ids: Vec<Uuid> = phase_rows.iter().map(|p| p.phase_id).collect();
    let module_rows = if phase_ids.is_empty() {
        vec![]
    } else {
        modules::Entity::find()
            .filter(modules::Column::PhaseId.is_in(phase_ids))
            .filter(modules::Column::IsDeleted.eq(false))
            .order_by_asc(modules::Column::PlanStartAt)
            .all(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    };

    let module_ids: Vec<Uuid> = module_rows.iter().map(|m| m.module_id).collect();
    let mut workflow_rows = if module_ids.is_empty() {
        vec![]
    } else {
        workflows::Entity::find()
            .filter(workflows::Column::ModuleId.is_in(module_ids))
            .filter(workflows::Column::IsDeleted.eq(false))
            .all(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    };
    workflow_rows.sort_by(|a, b| {
        cmp_sort_key_then_plan_start(&a.sort_key, &a.plan_start_at, &b.sort_key, &b.plan_start_at)
    });

    let wf_ids: Vec<Uuid> = workflow_rows.iter().map(|w| w.workflow_id).collect();
    let ticket_rows = if wf_ids.is_empty() {
        vec![]
    } else {
        tickets::Entity::find()
            .filter(tickets::Column::WorkflowId.is_in(wf_ids))
            .filter(tickets::Column::IsDeleted.eq(false))
            .all(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    };

    let mut tickets_by_wf: HashMap<Uuid, Vec<&tickets::Model>> = HashMap::new();
    for t in &ticket_rows {
        tickets_by_wf.entry(t.workflow_id).or_default().push(t);
    }

    let mut wfs_by_mod: HashMap<Uuid, Vec<WorkflowNodeDto>> = HashMap::new();
    for w in workflow_rows {
        let wt = tickets_by_wf
            .get(&w.workflow_id)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let total = wt.len();
        let finished = wt
            .iter()
            .filter(|t| t.status == entity::Status::Finished)
            .count();
        let progress = if total > 0 {
            ((finished as f64 / total as f64) * 100.0).round() as u8
        } else {
            0
        };
        let computed_end = if total > 0 && finished == total {
            wt.iter()
                .filter_map(|t| t.actual_end_at.map(to_utc))
                .max()
                .or_else(|| w.actual_end_at.map(to_utc))
        } else {
            None
        };

        let list = wfs_by_mod.entry(w.module_id).or_default();
        let num = list.len() + 1;
        list.push(WorkflowNodeDto {
            workflow_id: w.workflow_id,
            module_id: w.module_id,
            number: num,
            name: w.name,
            sort_key: w.sort_key,
            is_approved: w.is_approved,
            plan_start_at: to_utc(w.plan_start_at),
            plan_end_at: to_utc(w.plan_end_at),
            actual_start_at: w.actual_start_at.map(to_utc),
            actual_end_at: computed_end,
            ticket_count: total,
            progress,
        });
    }

    let mut mods_by_phase: HashMap<Uuid, Vec<ModuleNodeDto>> = HashMap::new();
    for m in module_rows {
        let wfs = wfs_by_mod.remove(&m.module_id).unwrap_or_default();
        let computed_end = if !wfs.is_empty() && wfs.iter().all(|w| w.actual_end_at.is_some()) {
            wfs.iter().filter_map(|w| w.actual_end_at).max()
        } else {
            None
        };
        mods_by_phase
            .entry(m.phase_id)
            .or_default()
            .push(ModuleNodeDto {
                module_id: m.module_id,
                phase_id: m.phase_id,
                name: m.name,
                plan_start_at: to_utc(m.plan_start_at),
                plan_end_at: to_utc(m.plan_end_at),
                actual_start_at: m.actual_start_at.map(to_utc),
                actual_end_at: computed_end,
                workflows: wfs,
            });
    }

    let phases_dto: Vec<PhaseNodeDto> = phase_rows
        .into_iter()
        .enumerate()
        .map(|(idx, p)| {
            let mods = mods_by_phase.remove(&p.phase_id).unwrap_or_default();
            let computed_end = if !mods.is_empty() && mods.iter().all(|m| m.actual_end_at.is_some())
            {
                mods.iter().filter_map(|m| m.actual_end_at).max()
            } else {
                None
            };
            PhaseNodeDto {
                phase_id: p.phase_id,
                stage_id: p.stage_id,
                number: idx + 1,
                name: p.name,
                description: p.description,
                sort_key: p.sort_key,
                plan_start_at: to_utc(p.plan_start_at),
                plan_end_at: to_utc(p.plan_end_at),
                actual_start_at: p.actual_start_at.map(to_utc),
                actual_end_at: computed_end,
                modules: mods,
            }
        })
        .collect();

    Ok(StageTreeDto {
        stage_id: stage.stage_id,
        project_id: stage.project_id,
        project_name: project
            .map(|p| p.name)
            .unwrap_or_else(|| "Project".to_string()),
        number: stage.number,
        name: stage.name,
        description: stage.description,
        plan_start_at: to_utc(stage.plan_start_at),
        plan_end_at: to_utc(stage.plan_end_at),
        actual_start_at: stage.actual_start_at.map(to_utc),
        actual_end_at: stage.actual_end_at.map(to_utc),
        phases: phases_dto,
    })
}

// ── Phases ────────────────────────────────────────────────────────────────────

pub async fn create_phase(
    db: &DatabaseConnection,
    user_id: Uuid,
    input: PhaseCreateInput,
) -> AppResult<Uuid> {
    let project_id = authz::resolve_stage_project(db, input.stage_id).await?;
    authz::assert_project_staff(db, project_id, user_id).await?;
    input
        .validate()
        .map_err(|e| AppError::Validation(first_validation_error(&e)))?;

    let mut siblings = phases::Entity::find()
        .filter(phases::Column::StageId.eq(input.stage_id))
        .filter(phases::Column::IsDeleted.eq(false))
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    siblings.sort_by(|a, b| {
        cmp_sort_key_then_plan_start(&a.sort_key, &a.plan_start_at, &b.sort_key, &b.plan_start_at)
    });

    let last_key = siblings.iter().rev().find_map(|p| p.sort_key.as_deref());
    let sort_key = generate_key_between(last_key, None).map_err(AppError::Internal)?;
    let desc = input.description.trim();

    let created = phases::ActiveModel {
        phase_id: ActiveValue::NotSet,
        number: ActiveValue::Set(None),
        actual_end_at: ActiveValue::Set(None),
        name: ActiveValue::Set(input.name.trim().to_string()),
        stage_id: ActiveValue::Set(input.stage_id),
        is_deleted: ActiveValue::Set(false),
        deleted_at: ActiveValue::Set(None),
        description: ActiveValue::Set(if desc.is_empty() {
            None
        } else {
            Some(desc.to_string())
        }),
        plan_start_at: ActiveValue::Set(to_fixed(input.plan_start)),
        plan_end_at: ActiveValue::Set(to_fixed(input.plan_end)),
        actual_start_at: ActiveValue::Set(None),
        sort_key: ActiveValue::Set(Some(sort_key)),
    }
    .insert(db)
    .await
    .map_err(|e| AppError::Internal(format!("Failed to create phase: {e}")))?;

    Ok(created.phase_id)
}

pub async fn update_phase(
    db: &DatabaseConnection,
    user_id: Uuid,
    input: PhaseUpdateInput,
) -> AppResult<()> {
    let project_id = authz::resolve_phase_project(db, input.phase_id).await?;
    authz::assert_project_staff(db, project_id, user_id).await?;
    input
        .validate()
        .map_err(|e| AppError::Validation(first_validation_error(&e)))?;

    let phase = phases::Entity::find_by_id(input.phase_id)
        .filter(phases::Column::IsDeleted.eq(false))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Phase not found.".into()))?;

    let desc = input.description.trim();
    let mut am: phases::ActiveModel = phase.into();
    am.name = ActiveValue::Set(input.name.trim().to_string());
    am.description = ActiveValue::Set(if desc.is_empty() {
        None
    } else {
        Some(desc.to_string())
    });
    am.plan_start_at = ActiveValue::Set(to_fixed(input.plan_start));
    am.plan_end_at = ActiveValue::Set(to_fixed(input.plan_end));
    am.update(db)
        .await
        .map_err(|e| AppError::Internal(format!("Failed to update phase: {e}")))?;
    Ok(())
}

pub async fn reorder_phase(
    db: &DatabaseConnection,
    user_id: Uuid,
    phase_id: Uuid,
    target_number: usize,
) -> AppResult<()> {
    let project_id = authz::resolve_phase_project(db, phase_id).await?;
    authz::assert_project_staff(db, project_id, user_id).await?;

    let phase = phases::Entity::find_by_id(phase_id)
        .filter(phases::Column::IsDeleted.eq(false))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Phase not found.".into()))?;

    let mut rows = phases::Entity::find()
        .filter(phases::Column::StageId.eq(phase.stage_id))
        .filter(phases::Column::IsDeleted.eq(false))
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    rows.sort_by(|a, b| {
        cmp_sort_key_then_plan_start(&a.sort_key, &a.plan_start_at, &b.sort_key, &b.plan_start_at)
    });

    let siblings: Vec<SortableSibling> = rows
        .iter()
        .map(|p| SortableSibling {
            id: p.phase_id,
            sort_key: p.sort_key.clone(),
        })
        .collect();

    if let ReorderOutcome::Moved(new_key) =
        reorder_by_sort_key(&siblings, phase_id, target_number).map_err(AppError::BadRequest)?
    {
        let mut am: phases::ActiveModel = phase.into();
        am.sort_key = ActiveValue::Set(Some(new_key));
        am.update(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
    }
    Ok(())
}

pub async fn cascade_soft_delete_phase(
    db: &DatabaseConnection,
    user_id: Uuid,
    phase_id: Uuid,
) -> AppResult<()> {
    let project_id = authz::resolve_phase_project(db, phase_id).await?;
    authz::assert_project_staff(db, project_id, user_id).await?;

    let txn = db
        .begin()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let phase = phases::Entity::find_by_id(phase_id)
        .filter(phases::Column::IsDeleted.eq(false))
        .one(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Phase not found.".into()))?;

    let now = Utc::now();
    let now_fixed = to_fixed(now);

    let mod_rows = modules::Entity::find()
        .filter(modules::Column::PhaseId.eq(phase_id))
        .filter(modules::Column::IsDeleted.eq(false))
        .all(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let mod_ids: Vec<Uuid> = mod_rows.iter().map(|m| m.module_id).collect();

    let wf_rows = if mod_ids.is_empty() {
        vec![]
    } else {
        workflows::Entity::find()
            .filter(workflows::Column::ModuleId.is_in(mod_ids.clone()))
            .filter(workflows::Column::IsDeleted.eq(false))
            .all(&txn)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    };
    let wf_ids: Vec<Uuid> = wf_rows.iter().map(|w| w.workflow_id).collect();

    soft_delete_workflow_subtree(&txn, &wf_ids, now).await?;

    if !mod_ids.is_empty() {
        modules::Entity::update_many()
            .col_expr(modules::Column::IsDeleted, Expr::value(true))
            .col_expr(modules::Column::DeletedAt, Expr::value(Some(now_fixed)))
            .filter(modules::Column::ModuleId.is_in(mod_ids))
            .exec(&txn)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
    }

    let mut pam: phases::ActiveModel = phase.into();
    pam.is_deleted = ActiveValue::Set(true);
    pam.deleted_at = ActiveValue::Set(Some(now_fixed));
    pam.number = ActiveValue::Set(None);
    pam.update(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    txn.commit()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))
}

// ── Modules ───────────────────────────────────────────────────────────────────

pub async fn create_module(
    db: &DatabaseConnection,
    user_id: Uuid,
    input: ModuleCreateInput,
) -> AppResult<Uuid> {
    let project_id = authz::resolve_phase_project(db, input.phase_id).await?;
    authz::assert_project_staff(db, project_id, user_id).await?;
    input
        .validate()
        .map_err(|e| AppError::Validation(first_validation_error(&e)))?;

    let txn = db
        .begin()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let created = modules::ActiveModel {
        module_id: ActiveValue::NotSet,
        name: ActiveValue::Set(input.name.trim().to_string()),
        actual_end_at: ActiveValue::Set(None),
        phase_id: ActiveValue::Set(input.phase_id),
        is_deleted: ActiveValue::Set(false),
        deleted_at: ActiveValue::Set(None),
        plan_start_at: ActiveValue::Set(to_fixed(input.plan_start)),
        plan_end_at: ActiveValue::Set(to_fixed(input.plan_end)),
        actual_start_at: ActiveValue::Set(None),
    }
    .insert(&txn)
    .await
    .map_err(|e| AppError::Internal(format!("Failed to create module: {e}")))?;

    rollup_phase_from_modules(&txn, input.phase_id).await?;

    txn.commit()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    Ok(created.module_id)
}

pub async fn update_module(
    db: &DatabaseConnection,
    user_id: Uuid,
    input: ModuleUpdateInput,
) -> AppResult<()> {
    let project_id = authz::resolve_module_project(db, input.module_id).await?;
    authz::assert_project_staff(db, project_id, user_id).await?;
    input
        .validate()
        .map_err(|e| AppError::Validation(first_validation_error(&e)))?;

    let txn = db
        .begin()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let module = modules::Entity::find_by_id(input.module_id)
        .filter(modules::Column::IsDeleted.eq(false))
        .one(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Module not found.".into()))?;

    let phase_id = module.phase_id;
    let mut am: modules::ActiveModel = module.into();
    am.name = ActiveValue::Set(input.name.trim().to_string());
    am.plan_start_at = ActiveValue::Set(to_fixed(input.plan_start));
    am.plan_end_at = ActiveValue::Set(to_fixed(input.plan_end));
    am.update(&txn)
        .await
        .map_err(|e| AppError::Internal(format!("Failed to update module details: {e}")))?;

    rollup_phase_from_modules(&txn, phase_id).await?;

    txn.commit()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))
}

pub async fn cascade_soft_delete_module(
    db: &DatabaseConnection,
    user_id: Uuid,
    module_id: Uuid,
) -> AppResult<()> {
    let project_id = authz::resolve_module_project(db, module_id).await?;
    authz::assert_project_staff(db, project_id, user_id).await?;

    let txn = db
        .begin()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let module = modules::Entity::find_by_id(module_id)
        .filter(modules::Column::IsDeleted.eq(false))
        .one(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Module not found.".into()))?;

    let phase_id = module.phase_id;
    let now = Utc::now();
    let now_fixed = to_fixed(now);

    let wf_rows = workflows::Entity::find()
        .filter(workflows::Column::ModuleId.eq(module_id))
        .filter(workflows::Column::IsDeleted.eq(false))
        .all(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let wf_ids: Vec<Uuid> = wf_rows.iter().map(|w| w.workflow_id).collect();

    soft_delete_workflow_subtree(&txn, &wf_ids, now).await?;

    let mut mam: modules::ActiveModel = module.into();
    mam.is_deleted = ActiveValue::Set(true);
    mam.deleted_at = ActiveValue::Set(Some(now_fixed));
    mam.update(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    crate::repo::tickets::rollup_phase_from_modules(&txn, phase_id).await?;

    txn.commit()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))
}

// ── Workflows ─────────────────────────────────────────────────────────────────

pub async fn create_workflow(
    db: &DatabaseConnection,
    user_id: Uuid,
    input: WorkflowCreateInput,
) -> AppResult<Uuid> {
    let project_id = authz::resolve_module_project(db, input.module_id).await?;
    authz::assert_project_staff(db, project_id, user_id).await?;
    input
        .validate()
        .map_err(|e| AppError::Validation(first_validation_error(&e)))?;

    let txn = db
        .begin()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let mut siblings = workflows::Entity::find()
        .filter(workflows::Column::ModuleId.eq(input.module_id))
        .filter(workflows::Column::IsDeleted.eq(false))
        .all(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    siblings.sort_by(|a, b| {
        cmp_sort_key_then_plan_start(&a.sort_key, &a.plan_start_at, &b.sort_key, &b.plan_start_at)
    });

    let last_key = siblings.iter().rev().find_map(|w| w.sort_key.as_deref());
    let sort_key = generate_key_between(last_key, None).map_err(AppError::Internal)?;

    let created = workflows::ActiveModel {
        workflow_id: ActiveValue::NotSet,
        name: ActiveValue::Set(input.name.trim().to_string()),
        actual_end_at: ActiveValue::Set(None),
        is_approved: ActiveValue::Set(input.is_approved),
        module_id: ActiveValue::Set(input.module_id),
        is_deleted: ActiveValue::Set(false),
        deleted_at: ActiveValue::Set(None),
        number: ActiveValue::Set(None),
        plan_start_at: ActiveValue::Set(to_fixed(input.plan_start)),
        plan_end_at: ActiveValue::Set(to_fixed(input.plan_end)),
        actual_start_at: ActiveValue::Set(None),
        sort_key: ActiveValue::Set(Some(sort_key)),
    }
    .insert(&txn)
    .await
    .map_err(|e| AppError::Internal(format!("Failed to create workflow: {e}")))?;

    rollup_module_and_phase(&txn, input.module_id).await?;

    txn.commit()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    Ok(created.workflow_id)
}

pub async fn update_workflow(
    db: &DatabaseConnection,
    user_id: Uuid,
    input: WorkflowUpdateInput,
) -> AppResult<()> {
    let project_id = authz::resolve_workflow_project(db, input.workflow_id).await?;
    authz::assert_project_staff(db, project_id, user_id).await?;
    input
        .validate()
        .map_err(|e| AppError::Validation(first_validation_error(&e)))?;

    let txn = db
        .begin()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let wf = workflows::Entity::find_by_id(input.workflow_id)
        .filter(workflows::Column::IsDeleted.eq(false))
        .one(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Workflow not found.".into()))?;

    let module_id = wf.module_id;
    let mut am: workflows::ActiveModel = wf.into();
    am.name = ActiveValue::Set(input.name.trim().to_string());
    am.plan_start_at = ActiveValue::Set(to_fixed(input.plan_start));
    am.plan_end_at = ActiveValue::Set(to_fixed(input.plan_end));
    am.update(&txn)
        .await
        .map_err(|e| AppError::Internal(format!("Failed to update workflow: {e}")))?;

    rollup_module_and_phase(&txn, module_id).await?;

    txn.commit()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))
}

pub async fn reorder_workflow(
    db: &DatabaseConnection,
    user_id: Uuid,
    workflow_id: Uuid,
    target_number: usize,
) -> AppResult<()> {
    let project_id = authz::resolve_workflow_project(db, workflow_id).await?;
    authz::assert_project_staff(db, project_id, user_id).await?;

    let wf = workflows::Entity::find_by_id(workflow_id)
        .filter(workflows::Column::IsDeleted.eq(false))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Workflow not found.".into()))?;

    let mut rows = workflows::Entity::find()
        .filter(workflows::Column::ModuleId.eq(wf.module_id))
        .filter(workflows::Column::IsDeleted.eq(false))
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    rows.sort_by(|a, b| {
        cmp_sort_key_then_plan_start(&a.sort_key, &a.plan_start_at, &b.sort_key, &b.plan_start_at)
    });

    let siblings: Vec<SortableSibling> = rows
        .iter()
        .map(|w| SortableSibling {
            id: w.workflow_id,
            sort_key: w.sort_key.clone(),
        })
        .collect();

    if let ReorderOutcome::Moved(new_key) =
        reorder_by_sort_key(&siblings, workflow_id, target_number).map_err(AppError::BadRequest)?
    {
        let mut am: workflows::ActiveModel = wf.into();
        am.sort_key = ActiveValue::Set(Some(new_key));
        am.update(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
    }
    Ok(())
}

pub async fn cascade_soft_delete_workflow(
    db: &DatabaseConnection,
    user_id: Uuid,
    workflow_id: Uuid,
) -> AppResult<()> {
    let project_id = authz::resolve_workflow_project(db, workflow_id).await?;
    authz::assert_project_staff(db, project_id, user_id).await?;

    let txn = db
        .begin()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let wf = workflows::Entity::find_by_id(workflow_id)
        .filter(workflows::Column::IsDeleted.eq(false))
        .one(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Workflow not found.".into()))?;

    let module_id = wf.module_id;
    soft_delete_workflow_subtree(&txn, &[workflow_id], Utc::now()).await?;
    rollup_module_and_phase(&txn, module_id).await?;

    txn.commit()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))
}

pub async fn get_workflow_context(
    db: &DatabaseConnection,
    user_id: Uuid,
    workflow_id: Uuid,
) -> AppResult<WorkflowContextDto> {
    let project_id = authz::resolve_workflow_project(db, workflow_id).await?;
    authz::assert_project_access(db, project_id, user_id).await?;

    let wf = workflows::Entity::find_by_id(workflow_id)
        .filter(workflows::Column::IsDeleted.eq(false))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Workflow not found.".into()))?;

    let module = modules::Entity::find_by_id(wf.module_id)
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Module not found.".into()))?;

    let phase = phases::Entity::find_by_id(module.phase_id)
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Phase not found.".into()))?;

    let stage = stages::Entity::find_by_id(phase.stage_id)
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Stage not found.".into()))?;

    let project = projects::Entity::find_by_id(project_id)
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Project not found.".into()))?;

    let mut stage_phases = phases::Entity::find()
        .filter(phases::Column::StageId.eq(stage.stage_id))
        .filter(phases::Column::IsDeleted.eq(false))
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    stage_phases.sort_by(|a, b| {
        cmp_sort_key_then_plan_start(&a.sort_key, &a.plan_start_at, &b.sort_key, &b.plan_start_at)
    });
    let phase_number = stage_phases
        .iter()
        .position(|p| p.phase_id == phase.phase_id)
        .map(|i| i + 1)
        .unwrap_or(1);

    // Load tickets + assignees + tags
    let ticket_rows = tickets::Entity::find()
        .filter(tickets::Column::WorkflowId.eq(workflow_id))
        .filter(tickets::Column::IsDeleted.eq(false))
        .order_by_asc(tickets::Column::AssignmentDate)
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let ticket_ids: Vec<Uuid> = ticket_rows.iter().map(|t| t.ticket_id).collect();
    let assigned_rows = if ticket_ids.is_empty() {
        vec![]
    } else {
        ticket_assigned::Entity::find()
            .filter(ticket_assigned::Column::TicketId.is_in(ticket_ids.clone()))
            .all(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    };

    let ttag_rows = if ticket_ids.is_empty() {
        vec![]
    } else {
        ticket_tags::Entity::find()
            .filter(ticket_tags::Column::TicketId.is_in(ticket_ids))
            .all(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    };

    let tag_rows = tags::Entity::find()
        .filter(tags::Column::IsDeleted.eq(false))
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let tag_map: HashMap<Uuid, TagDto> = tag_rows
        .into_iter()
        .map(|t| {
            (
                t.tag_id,
                TagDto {
                    tag_id: t.tag_id,
                    name: t.name,
                    description: t.description,
                    color: t.color,
                    is_protected: t.is_protected,
                },
            )
        })
        .collect();

    // Load non-client project members
    let ra_rows = role_assignments::Entity::find()
        .filter(role_assignments::Column::ProjectId.eq(project_id))
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let mut profile_ids: Vec<Uuid> = ra_rows.iter().map(|r| r.user_id).collect();
    for a in &assigned_rows {
        profile_ids.push(a.profile_id);
    }
    for t in &ticket_rows {
        if let Some(w) = t.watcher_id {
            profile_ids.push(w);
        }
    }
    profile_ids.sort();
    profile_ids.dedup();

    let profile_rows = if profile_ids.is_empty() {
        vec![]
    } else {
        profiles::Entity::find()
            .filter(profiles::Column::ProfileId.is_in(profile_ids))
            .filter(profiles::Column::IsDeleted.eq(false))
            .all(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    };
    let profile_map: HashMap<Uuid, TicketAssigneeDto> = profile_rows
        .iter()
        .map(|p| {
            (
                p.profile_id,
                TicketAssigneeDto {
                    profile_id: p.profile_id,
                    first_name: p.first_name.clone(),
                    last_name: p.last_name.clone(),
                    email: p.email.clone(),
                },
            )
        })
        .collect();

    let member_ids: std::collections::HashSet<Uuid> = ra_rows.iter().map(|r| r.user_id).collect();
    let mut project_members: Vec<TicketAssigneeDto> = profile_rows
        .into_iter()
        .filter(|p| p.client_id.is_none() && member_ids.contains(&p.profile_id))
        .map(|p| TicketAssigneeDto {
            profile_id: p.profile_id,
            first_name: p.first_name,
            last_name: p.last_name,
            email: p.email,
        })
        .collect();
    project_members.sort_by(|a, b| a.first_name.cmp(&b.first_name));

    let mut assignees_by_ticket: HashMap<Uuid, Vec<TicketAssigneeDto>> = HashMap::new();
    for a in assigned_rows {
        if let Some(p) = profile_map.get(&a.profile_id) {
            assignees_by_ticket
                .entry(a.ticket_id)
                .or_default()
                .push(p.clone());
        }
    }
    let mut tags_by_ticket: HashMap<Uuid, Vec<TagDto>> = HashMap::new();
    for tt in ttag_rows {
        if let Some(tag) = tag_map.get(&tt.tag_id) {
            tags_by_ticket
                .entry(tt.ticket_id)
                .or_default()
                .push(tag.clone());
        }
    }

    let tickets_dto: Vec<TicketDto> = ticket_rows
        .into_iter()
        .map(|t| TicketDto {
            ticket_id: t.ticket_id,
            workflow_id: t.workflow_id,
            parent_id: t.parent_id,
            name: t.name,
            description: t.description,
            status: entity_to_ticket_status(&t.status),
            plan_start_at: t.plan_start_at.map(to_utc),
            plan_end_at: to_utc(t.plan_end_at),
            actual_start_at: t.actual_start_at.map(to_utc),
            actual_end_at: t.actual_end_at.map(to_utc),
            watcher_id: t.watcher_id,
            watcher_name: t
                .watcher_id
                .and_then(|wid| profile_map.get(&wid).map(|p| p.full_name())),
            api_method: t.api_method.as_ref().map(entity_to_api_method),
            api_route: t.api_route,
            issue_id: t.issue_id,
            assignees: assignees_by_ticket.remove(&t.ticket_id).unwrap_or_default(),
            tags: tags_by_ticket.remove(&t.ticket_id).unwrap_or_default(),
        })
        .collect();

    Ok(WorkflowContextDto {
        workflow_id: wf.workflow_id,
        workflow_name: wf.name,
        module_id: module.module_id,
        module_name: module.name,
        phase_id: phase.phase_id,
        phase_number,
        phase_name: phase.name,
        stage_id: stage.stage_id,
        stage_name: stage.name,
        project_id,
        project_name: project.name,
        tickets: tickets_dto,
        project_members,
    })
}

pub async fn get_project_gantt(
    db: &DatabaseConnection,
    user_id: Uuid,
    project_id: Uuid,
) -> AppResult<ProjectGanttDto> {
    authz::assert_project_access(db, project_id, user_id).await?;

    let project = projects::Entity::find_by_id(project_id)
        .filter(projects::Column::IsDeleted.eq(false))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Project not found.".into()))?;

    let stage_rows = stages::Entity::find()
        .filter(stages::Column::ProjectId.eq(project_id))
        .filter(stages::Column::IsDeleted.eq(false))
        .order_by_asc(stages::Column::Number)
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let stage_ids: Vec<Uuid> = stage_rows.iter().map(|s| s.stage_id).collect();

    let mut phase_rows = if stage_ids.is_empty() {
        vec![]
    } else {
        phases::Entity::find()
            .filter(phases::Column::StageId.is_in(stage_ids))
            .filter(phases::Column::IsDeleted.eq(false))
            .all(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    };
    phase_rows.sort_by(|a, b| {
        cmp_sort_key_then_plan_start(&a.sort_key, &a.plan_start_at, &b.sort_key, &b.plan_start_at)
    });
    let phase_ids: Vec<Uuid> = phase_rows.iter().map(|p| p.phase_id).collect();

    let module_rows = if phase_ids.is_empty() {
        vec![]
    } else {
        modules::Entity::find()
            .filter(modules::Column::PhaseId.is_in(phase_ids))
            .filter(modules::Column::IsDeleted.eq(false))
            .order_by_asc(modules::Column::PlanStartAt)
            .all(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    };
    let module_ids: Vec<Uuid> = module_rows.iter().map(|m| m.module_id).collect();

    let mut workflow_rows = if module_ids.is_empty() {
        vec![]
    } else {
        workflows::Entity::find()
            .filter(workflows::Column::ModuleId.is_in(module_ids))
            .filter(workflows::Column::IsDeleted.eq(false))
            .all(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    };
    workflow_rows.sort_by(|a, b| {
        cmp_sort_key_then_plan_start(&a.sort_key, &a.plan_start_at, &b.sort_key, &b.plan_start_at)
    });

    Ok(ProjectGanttDto {
        project_id,
        project_name: project.name,
        phases: phase_rows
            .into_iter()
            .enumerate()
            .map(|(idx, p)| GanttRowDto {
                id: p.phase_id,
                name: p.name,
                number: Some(p.number.map(|n| n as usize).unwrap_or(idx + 1)),
                plan_start_at: to_utc(p.plan_start_at),
                plan_end_at: to_utc(p.plan_end_at),
                actual_start_at: p.actual_start_at.map(to_utc),
                actual_end_at: p.actual_end_at.map(to_utc),
            })
            .collect(),
        modules: module_rows
            .into_iter()
            .map(|m| GanttRowDto {
                id: m.module_id,
                name: m.name,
                number: None,
                plan_start_at: to_utc(m.plan_start_at),
                plan_end_at: to_utc(m.plan_end_at),
                actual_start_at: m.actual_start_at.map(to_utc),
                actual_end_at: m.actual_end_at.map(to_utc),
            })
            .collect(),
        workflows: workflow_rows
            .into_iter()
            .enumerate()
            .map(|(idx, w)| GanttRowDto {
                id: w.workflow_id,
                name: w.name,
                number: Some(w.number.map(|n| n as usize).unwrap_or(idx + 1)),
                plan_start_at: to_utc(w.plan_start_at),
                plan_end_at: to_utc(w.plan_end_at),
                actual_start_at: w.actual_start_at.map(to_utc),
                actual_end_at: w.actual_end_at.map(to_utc),
            })
            .collect(),
    })
}
