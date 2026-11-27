use crate::authz;
use crate::repo::{is_unique_violation, to_fixed, to_utc};
use chrono::Utc;
use domain::{
    AppError, AppResult, CLIENT_VIEWER_ROLE, CountProgressDto, ExpiringTicketDto,
    PROJECT_OWNER_ROLE, ProjectCardDto, ProjectCreateInput, ProjectMemberDto, ProjectStatsDto,
    ProjectStructureDto, ProjectUpdateInput, StageSummaryDto, TeamMemberDto,
    compute_project_status, first_validation_error,
};
use entity::{
    clients, contracts, department, gates, modules, phases, profiles, projects, role_assignments,
    roles, stages, tickets, workflows,
};
use garde::Validate;
use sea_orm::{
    ActiveModelTrait, ActiveValue, ColumnTrait, Condition, DatabaseConnection, EntityTrait,
    QueryFilter, QueryOrder, QuerySelect, TransactionTrait,
};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

/// Lists all projects visible to the authenticated user:
/// - Via `RoleAssignments` (staff & pre-assigned clients)
/// - Via active `Contracts.client_id` (Bug Fix #1: clients who signed up after project creation!)
///
/// Zero N+1 writes during reads (Bug Fix #3).
pub async fn list_projects_for_member(
    db: &DatabaseConnection,
    user_id: Uuid,
) -> AppResult<Vec<ProjectCardDto>> {
    let profile = authz::get_active_profile(db, user_id).await?;

    let assignments = role_assignments::Entity::find()
        .filter(role_assignments::Column::UserId.eq(user_id))
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let owner_role_id = roles::Entity::find()
        .filter(roles::Column::Name.eq(PROJECT_OWNER_ROLE))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .map(|r| r.role_id);

    let mut project_ids: HashSet<Uuid> = assignments.iter().map(|a| a.project_id).collect();
    let owner_project_ids: HashSet<Uuid> = if profile.client_id.is_none() {
        assignments
            .iter()
            .filter(|a| Some(a.role_id) == owner_role_id)
            .map(|a| a.project_id)
            .collect()
    } else {
        HashSet::new()
    };

    // Include any project contracted to this client company (fixes post-creation client signup access)
    if let Some(cid) = profile.client_id {
        let client_contracts = contracts::Entity::find()
            .filter(contracts::Column::ClientId.eq(cid))
            .filter(contracts::Column::IsDeleted.eq(false))
            .all(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
        for c in client_contracts {
            project_ids.insert(c.project_id);
        }
    }

    if project_ids.is_empty() {
        return Ok(vec![]);
    }

    let id_vec: Vec<Uuid> = project_ids.into_iter().collect();
    let project_rows = projects::Entity::find()
        .filter(projects::Column::ProjectId.is_in(id_vec.clone()))
        .filter(projects::Column::IsDeleted.eq(false))
        .order_by_asc(projects::Column::Name)
        .limit(200)
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let contract_rows = contracts::Entity::find()
        .filter(contracts::Column::ProjectId.is_in(id_vec.clone()))
        .filter(contracts::Column::IsDeleted.eq(false))
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let client_ids: Vec<Uuid> = contract_rows.iter().map(|c| c.client_id).collect();
    let client_rows = if client_ids.is_empty() {
        vec![]
    } else {
        clients::Entity::find()
            .filter(clients::Column::ClientId.is_in(client_ids))
            .all(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    };
    let client_names: HashMap<Uuid, String> = client_rows
        .into_iter()
        .map(|c| (c.client_id, c.client_name))
        .collect();
    let contracts_by_project: HashMap<Uuid, contracts::Model> = contract_rows
        .into_iter()
        .map(|c| (c.project_id, c))
        .collect();

    let stage_rows = stages::Entity::find()
        .filter(stages::Column::ProjectId.is_in(id_vec))
        .filter(stages::Column::IsDeleted.eq(false))
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let mut stage_totals: HashMap<Uuid, (usize, usize)> = HashMap::new();
    for st in stage_rows {
        let entry = stage_totals.entry(st.project_id).or_insert((0, 0));
        entry.0 += 1;
        if st.actual_end_at.is_some() {
            entry.1 += 1;
        }
    }

    Ok(project_rows
        .into_iter()
        .map(|p| {
            let contract = contracts_by_project.get(&p.project_id);
            let contract_signed = contract.is_some_and(|c| {
                c.client_signature.is_some() && c.project_owner_signature.is_some()
            });
            let (total_stages, finished_stages) =
                stage_totals.get(&p.project_id).copied().unwrap_or((0, 0));
            let computed = compute_project_status(contract_signed, total_stages, finished_stages);

            ProjectCardDto {
                project_id: p.project_id,
                name: p.name,
                description: p.description,
                status: computed,
                client_id: contract.map(|c| c.client_id),
                client_name: contract.and_then(|c| client_names.get(&c.client_id).cloned()),
                plan_start_at: to_utc(p.plan_start_at),
                plan_end_at: to_utc(p.plan_end_at),
                actual_start_at: p.actual_start_at.map(to_utc),
                actual_end_at: p.actual_end_at.map(to_utc),
                is_owner: owner_project_ids.contains(&p.project_id),
            }
        })
        .collect())
}

pub async fn get_project_structure(
    db: &DatabaseConnection,
    user_id: Uuid,
    project_id: Uuid,
) -> AppResult<ProjectStructureDto> {
    let access = authz::assert_project_access(db, project_id, user_id).await?;

    let project = projects::Entity::find_by_id(project_id)
        .filter(projects::Column::IsDeleted.eq(false))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Project not found.".into()))?;

    let contract = contracts::Entity::find()
        .filter(contracts::Column::ProjectId.eq(project_id))
        .filter(contracts::Column::IsDeleted.eq(false))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let client_name = if let Some(c) = &contract {
        clients::Entity::find_by_id(c.client_id)
            .one(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
            .map(|cl| cl.client_name)
    } else {
        None
    };

    let stage_rows = stages::Entity::find()
        .filter(stages::Column::ProjectId.eq(project_id))
        .filter(stages::Column::IsDeleted.eq(false))
        .order_by_asc(stages::Column::Number)
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let stage_ids: Vec<Uuid> = stage_rows.iter().map(|s| s.stage_id).collect();
    let gate_rows = if stage_ids.is_empty() {
        vec![]
    } else {
        gates::Entity::find()
            .filter(gates::Column::StageId.is_in(stage_ids.clone()))
            .all(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    };

    let mut approved_stages: HashSet<Uuid> = HashSet::new();
    for g in gate_rows {
        if g.status == entity::GateStatus::Approved {
            approved_stages.insert(g.stage_id);
        }
    }

    // Compute project & per-stage stats & expiring tickets
    let phase_rows = if stage_ids.is_empty() {
        vec![]
    } else {
        phases::Entity::find()
            .filter(phases::Column::StageId.is_in(stage_ids))
            .filter(phases::Column::IsDeleted.eq(false))
            .all(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    };
    let phase_ids: Vec<Uuid> = phase_rows.iter().map(|p| p.phase_id).collect();
    let module_rows = if phase_ids.is_empty() {
        vec![]
    } else {
        modules::Entity::find()
            .filter(modules::Column::PhaseId.is_in(phase_ids))
            .filter(modules::Column::IsDeleted.eq(false))
            .all(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    };
    let module_ids: Vec<Uuid> = module_rows.iter().map(|m| m.module_id).collect();
    let workflow_rows = if module_ids.is_empty() {
        vec![]
    } else {
        workflows::Entity::find()
            .filter(workflows::Column::ModuleId.is_in(module_ids))
            .filter(workflows::Column::IsDeleted.eq(false))
            .all(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    };
    let workflow_ids: Vec<Uuid> = workflow_rows.iter().map(|w| w.workflow_id).collect();
    let ticket_rows = if workflow_ids.is_empty() {
        vec![]
    } else {
        tickets::Entity::find()
            .filter(tickets::Column::WorkflowId.is_in(workflow_ids))
            .filter(tickets::Column::IsDeleted.eq(false))
            .all(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    };

    let mut mods_by_phase: HashMap<Uuid, Vec<&modules::Model>> = HashMap::new();
    for m in &module_rows {
        mods_by_phase.entry(m.phase_id).or_default().push(m);
    }

    let phase_to_stage: HashMap<Uuid, Uuid> = phase_rows
        .iter()
        .map(|p| (p.phase_id, p.stage_id))
        .collect();
    let module_to_stage: HashMap<Uuid, Uuid> = module_rows
        .iter()
        .filter_map(|m| {
            phase_to_stage
                .get(&m.phase_id)
                .map(|&sid| (m.module_id, sid))
        })
        .collect();
    let workflow_to_stage: HashMap<Uuid, Uuid> = workflow_rows
        .iter()
        .filter_map(|w| {
            module_to_stage
                .get(&w.module_id)
                .map(|&sid| (w.workflow_id, sid))
        })
        .collect();

    let mut stage_phase_counts: HashMap<Uuid, (usize, usize)> = HashMap::new();
    let mut stage_module_counts: HashMap<Uuid, (usize, usize)> = HashMap::new();
    let mut stage_workflow_counts: HashMap<Uuid, (usize, usize)> = HashMap::new();
    let mut stage_ticket_counts: HashMap<Uuid, (usize, usize)> = HashMap::new();

    for p in &phase_rows {
        let is_done = mods_by_phase
            .get(&p.phase_id)
            .is_some_and(|list| !list.is_empty() && list.iter().all(|m| m.actual_end_at.is_some()));
        let entry = stage_phase_counts.entry(p.stage_id).or_insert((0, 0));
        entry.1 += 1;
        if is_done {
            entry.0 += 1;
        }
    }
    for m in &module_rows {
        if let Some(&sid) = module_to_stage.get(&m.module_id) {
            let entry = stage_module_counts.entry(sid).or_insert((0, 0));
            entry.1 += 1;
            if m.actual_end_at.is_some() {
                entry.0 += 1;
            }
        }
    }
    for w in &workflow_rows {
        if let Some(&sid) = workflow_to_stage.get(&w.workflow_id) {
            let entry = stage_workflow_counts.entry(sid).or_insert((0, 0));
            entry.1 += 1;
            if w.actual_end_at.is_some() {
                entry.0 += 1;
            }
        }
    }
    for t in &ticket_rows {
        if let Some(&sid) = workflow_to_stage.get(&t.workflow_id) {
            let entry = stage_ticket_counts.entry(sid).or_insert((0, 0));
            entry.1 += 1;
            if t.status == entity::Status::Finished {
                entry.0 += 1;
            }
        }
    }

    let stages_dto: Vec<StageSummaryDto> = stage_rows
        .iter()
        .map(|s| {
            let (p_done, p_total) = stage_phase_counts
                .get(&s.stage_id)
                .copied()
                .unwrap_or((0, 0));
            let (m_done, m_total) = stage_module_counts
                .get(&s.stage_id)
                .copied()
                .unwrap_or((0, 0));
            let (w_done, w_total) = stage_workflow_counts
                .get(&s.stage_id)
                .copied()
                .unwrap_or((0, 0));
            let (t_done, t_total) = stage_ticket_counts
                .get(&s.stage_id)
                .copied()
                .unwrap_or((0, 0));
            StageSummaryDto {
                stage_id: s.stage_id,
                project_id: s.project_id,
                number: s.number,
                name: s.name.clone(),
                description: s.description.clone(),
                plan_start_at: to_utc(s.plan_start_at),
                plan_end_at: to_utc(s.plan_end_at),
                actual_start_at: s.actual_start_at.map(to_utc),
                actual_end_at: s.actual_end_at.map(to_utc),
                approved: approved_stages.contains(&s.stage_id),
                phases: CountProgressDto {
                    done: p_done,
                    total: p_total,
                },
                modules: CountProgressDto {
                    done: m_done,
                    total: m_total,
                },
                workflows: CountProgressDto {
                    done: w_done,
                    total: w_total,
                },
                tickets: CountProgressDto {
                    done: t_done,
                    total: t_total,
                },
            }
        })
        .collect();

    let phases_done = phase_rows
        .iter()
        .filter(|p| {
            let children = mods_by_phase.get(&p.phase_id);
            children.is_some_and(|list| {
                !list.is_empty() && list.iter().all(|m| m.actual_end_at.is_some())
            })
        })
        .count();
    let modules_done = module_rows
        .iter()
        .filter(|m| m.actual_end_at.is_some())
        .count();
    let workflows_done = workflow_rows
        .iter()
        .filter(|w| w.actual_end_at.is_some())
        .count();
    let tickets_done = ticket_rows
        .iter()
        .filter(|t| t.status == entity::Status::Finished)
        .count();

    let now = Utc::now();
    let mut unfinished: Vec<&tickets::Model> = ticket_rows
        .iter()
        .filter(|t| t.status != entity::Status::Finished)
        .collect();
    unfinished.sort_by_key(|t| to_utc(t.plan_end_at));

    let expiring_tickets: Vec<ExpiringTicketDto> = unfinished
        .into_iter()
        .take(5)
        .map(|t| {
            let end = to_utc(t.plan_end_at);
            let secs = (end - now).num_seconds();
            let days_left = if secs <= 0 {
                0
            } else {
                (secs + 86_399) / 86_400
            };
            ExpiringTicketDto {
                ticket_id: t.ticket_id,
                name: t.name.clone(),
                workflow_id: t.workflow_id,
                plan_end_at: end,
                days_left,
            }
        })
        .collect();

    let contract_signed = contract
        .as_ref()
        .is_some_and(|c| c.client_signature.is_some() && c.project_owner_signature.is_some());
    let finished_stages = stage_rows
        .iter()
        .filter(|s| s.actual_end_at.is_some())
        .count();
    let computed_status =
        compute_project_status(contract_signed, stage_rows.len(), finished_stages);

    Ok(ProjectStructureDto {
        project: ProjectCardDto {
            project_id: project.project_id,
            name: project.name,
            description: project.description,
            status: computed_status,
            client_id: contract.as_ref().map(|c| c.client_id),
            client_name,
            plan_start_at: to_utc(project.plan_start_at),
            plan_end_at: to_utc(project.plan_end_at),
            actual_start_at: project.actual_start_at.map(to_utc),
            actual_end_at: project.actual_end_at.map(to_utc),
            is_owner: access.is_owner,
        },
        stages: stages_dto,
        stats: ProjectStatsDto {
            phases: CountProgressDto {
                done: phases_done,
                total: phase_rows.len(),
            },
            modules: CountProgressDto {
                done: modules_done,
                total: module_rows.len(),
            },
            workflows: CountProgressDto {
                done: workflows_done,
                total: workflow_rows.len(),
            },
            tickets: CountProgressDto {
                done: tickets_done,
                total: ticket_rows.len(),
            },
            expiring_tickets,
        },
    })
}

pub async fn get_project_name(
    db: &DatabaseConnection,
    user_id: Uuid,
    project_id: Uuid,
) -> AppResult<String> {
    authz::assert_project_access(db, project_id, user_id).await?;
    let project = projects::Entity::find_by_id(project_id)
        .filter(projects::Column::IsDeleted.eq(false))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Project not found.".into()))?;
    Ok(project.name)
}

pub async fn create_project(
    db: &DatabaseConnection,
    user_id: Uuid,
    input: ProjectCreateInput,
) -> AppResult<ProjectCardDto> {
    let profile = authz::get_active_profile(db, user_id).await?;
    if profile.client_id.is_some() {
        return Err(AppError::Forbidden(
            "Clients cannot create projects.".into(),
        ));
    }
    input
        .validate()
        .map_err(|e| AppError::Validation(first_validation_error(&e)))?;

    let owner_role = roles::Entity::find()
        .filter(roles::Column::Name.eq(PROJECT_OWNER_ROLE))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::Internal("Project Owner role not found.".into()))?;

    let client_viewer_role = roles::Entity::find()
        .filter(roles::Column::Name.eq(CLIENT_VIEWER_ROLE))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let client = clients::Entity::find_by_id(input.client_id)
        .filter(clients::Column::IsDeleted.eq(false))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Selected client not found.".into()))?;

    let txn = db
        .begin()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let desc = input.description.trim();
    let created = projects::ActiveModel {
        project_id: ActiveValue::NotSet,
        actual_end_at: ActiveValue::Set(None),
        is_deleted: ActiveValue::Set(false),
        deleted_at: ActiveValue::Set(None),
        name: ActiveValue::Set(input.name.trim().to_string()),
        description: ActiveValue::Set(if desc.is_empty() {
            None
        } else {
            Some(desc.to_string())
        }),
        plan_end_at: ActiveValue::Set(to_fixed(input.plan_end)),
        plan_start_at: ActiveValue::Set(to_fixed(input.plan_start)),
        status: ActiveValue::Set(entity::ProjectStatus::Pending),
        actual_start_at: ActiveValue::Set(None),
    }
    .insert(&txn)
    .await
    .map_err(|e| AppError::Internal(format!("Failed to create project: {e}")))?;

    role_assignments::ActiveModel {
        role_id: ActiveValue::Set(owner_role.role_id),
        user_id: ActiveValue::Set(user_id),
        project_id: ActiveValue::Set(created.project_id),
    }
    .insert(&txn)
    .await
    .map_err(|e| AppError::Internal(format!("Failed to assign Project Owner: {e}")))?;

    contracts::ActiveModel {
        contract_id: ActiveValue::NotSet,
        project_id: ActiveValue::Set(created.project_id),
        client_id: ActiveValue::Set(client.client_id),
        file_path: ActiveValue::Set(None),
        client_signature: ActiveValue::Set(None),
        is_deleted: ActiveValue::Set(false),
        deleted_at: ActiveValue::Set(None),
        project_owner_signature: ActiveValue::Set(None),
        client_signed_at: ActiveValue::Set(None),
        project_owner_signed_at: ActiveValue::Set(None),
        contract_name: ActiveValue::Set(None),
        client_initials: ActiveValue::Set(None),
        project_owner_initials: ActiveValue::Set(None),
    }
    .insert(&txn)
    .await
    .map_err(|e| AppError::Internal(format!("Failed to initialize contract: {e}")))?;

    if let Some(cv_role) = client_viewer_role {
        let client_profiles = profiles::Entity::find()
            .filter(profiles::Column::ClientId.eq(client.client_id))
            .filter(profiles::Column::IsDeleted.eq(false))
            .all(&txn)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
        for cp in client_profiles {
            let am = role_assignments::ActiveModel {
                role_id: ActiveValue::Set(cv_role.role_id),
                user_id: ActiveValue::Set(cp.profile_id),
                project_id: ActiveValue::Set(created.project_id),
            };
            let _ = am.insert(&txn).await;
        }
    }

    txn.commit()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    Ok(ProjectCardDto {
        project_id: created.project_id,
        name: created.name,
        description: created.description,
        status: domain::ProjectStatus::Pending,
        client_id: Some(client.client_id),
        client_name: Some(client.client_name),
        plan_start_at: to_utc(created.plan_start_at),
        plan_end_at: to_utc(created.plan_end_at),
        actual_start_at: None,
        actual_end_at: None,
        is_owner: true,
    })
}

pub async fn update_project(
    db: &DatabaseConnection,
    user_id: Uuid,
    input: ProjectUpdateInput,
) -> AppResult<()> {
    authz::assert_project_owner(
        db,
        input.project_id,
        user_id,
        "Only the Project Owner can edit this project.",
    )
    .await?;
    input
        .validate()
        .map_err(|e| AppError::Validation(first_validation_error(&e)))?;

    let txn = db
        .begin()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let existing = projects::Entity::find_by_id(input.project_id)
        .filter(projects::Column::IsDeleted.eq(false))
        .one(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Project not found.".into()))?;

    let desc = input.description.trim();
    let mut am: projects::ActiveModel = existing.into();
    am.name = ActiveValue::Set(input.name.trim().to_string());
    am.description = ActiveValue::Set(if desc.is_empty() {
        None
    } else {
        Some(desc.to_string())
    });
    am.plan_start_at = ActiveValue::Set(to_fixed(input.plan_start));
    am.plan_end_at = ActiveValue::Set(to_fixed(input.plan_end));
    am.update(&txn)
        .await
        .map_err(|e| AppError::Internal(format!("Failed to update project: {e}")))?;

    if let Some(new_client_id) = input.client_id
        && let Some(contract) = contracts::Entity::find()
            .filter(contracts::Column::ProjectId.eq(input.project_id))
            .one(&txn)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    {
        let mut cam: contracts::ActiveModel = contract.into();
        cam.client_id = ActiveValue::Set(new_client_id);
        cam.update(&txn)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
    }

    txn.commit()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))
}

pub async fn soft_delete_project(
    db: &DatabaseConnection,
    user_id: Uuid,
    project_id: Uuid,
    confirmation_name: &str,
) -> AppResult<()> {
    authz::assert_project_owner(
        db,
        project_id,
        user_id,
        "Only the Project Owner can delete this project.",
    )
    .await?;

    let project = projects::Entity::find_by_id(project_id)
        .filter(projects::Column::IsDeleted.eq(false))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Project not found.".into()))?;

    if project.name != confirmation_name {
        return Err(AppError::Validation("Project name does not match.".into()));
    }

    let mut am: projects::ActiveModel = project.into();
    am.is_deleted = ActiveValue::Set(true);
    am.deleted_at = ActiveValue::Set(Some(to_fixed(Utc::now())));
    am.update(db)
        .await
        .map_err(|e| AppError::Internal(format!("Failed to delete project: {e}")))?;

    Ok(())
}

pub async fn list_project_members(
    db: &DatabaseConnection,
    user_id: Uuid,
    project_id: Uuid,
) -> AppResult<Vec<ProjectMemberDto>> {
    authz::assert_project_access(db, project_id, user_id).await?;

    let assignments = role_assignments::Entity::find()
        .filter(role_assignments::Column::ProjectId.eq(project_id))
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    if assignments.is_empty() {
        return Ok(vec![]);
    }

    let role_ids: Vec<Uuid> = assignments.iter().map(|a| a.role_id).collect();
    let user_ids: Vec<Uuid> = assignments.iter().map(|a| a.user_id).collect();

    let role_rows = roles::Entity::find()
        .filter(roles::Column::RoleId.is_in(role_ids))
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let role_map: HashMap<Uuid, String> =
        role_rows.into_iter().map(|r| (r.role_id, r.name)).collect();

    let profile_rows = profiles::Entity::find()
        .filter(profiles::Column::ProfileId.is_in(user_ids))
        .filter(profiles::Column::IsDeleted.eq(false))
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let dept_rows = department::Entity::find()
        .filter(department::Column::IsDeleted.eq(false))
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let dept_map: HashMap<Uuid, String> = dept_rows
        .into_iter()
        .map(|d| (d.department_id, d.name))
        .collect();

    let profile_map: HashMap<Uuid, profiles::Model> = profile_rows
        .into_iter()
        .map(|p| (p.profile_id, p))
        .collect();

    let mut out = Vec::new();
    for a in assignments {
        if let Some(p) = profile_map.get(&a.user_id) {
            out.push(ProjectMemberDto {
                user_id: p.profile_id,
                role_id: a.role_id,
                role_name: role_map.get(&a.role_id).cloned().unwrap_or_default(),
                first_name: p.first_name.clone(),
                last_name: p.last_name.clone(),
                email: p.email.clone(),
                department_name: p.department_id.and_then(|id| dept_map.get(&id).cloned()),
                is_client: p.client_id.is_some(),
            });
        }
    }
    out.sort_by(|a, b| a.first_name.cmp(&b.first_name));
    Ok(out)
}

/// Guarded staff search for ManageMembersModal (excludes clients, uses pg_trgm ILIKE indexes).
pub async fn search_staff_profiles(
    db: &DatabaseConnection,
    caller_id: Uuid,
    query: &str,
) -> AppResult<Vec<TeamMemberDto>> {
    authz::assert_staff(db, caller_id).await?;
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(vec![]);
    }
    let pattern = format!("%{trimmed}%");
    use sea_orm::sea_query::{Expr, extension::postgres::PgExpr};
    let rows = profiles::Entity::find()
        .filter(profiles::Column::IsDeleted.eq(false))
        .filter(profiles::Column::ClientId.is_null())
        .filter(
            Condition::any()
                .add(Expr::col(profiles::Column::FirstName).ilike(pattern.clone()))
                .add(Expr::col(profiles::Column::LastName).ilike(pattern.clone()))
                .add(Expr::col(profiles::Column::Email).ilike(pattern)),
        )
        .order_by_asc(profiles::Column::FirstName)
        .limit(20)
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let depts = department::Entity::find()
        .filter(department::Column::IsDeleted.eq(false))
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let dept_map: HashMap<Uuid, String> = depts
        .into_iter()
        .map(|d| (d.department_id, d.name))
        .collect();

    Ok(rows
        .into_iter()
        .map(|p| TeamMemberDto {
            profile_id: p.profile_id,
            first_name: p.first_name,
            last_name: p.last_name,
            email: p.email,
            phone: p.phone,
            job_title: p.job_title,
            department_id: p.department_id,
            department_name: p.department_id.and_then(|id| dept_map.get(&id).cloned()),
        })
        .collect())
}

pub async fn add_project_member(
    db: &DatabaseConnection,
    caller_id: Uuid,
    project_id: Uuid,
    profile_id: Uuid,
    role_name: &str,
) -> AppResult<()> {
    authz::assert_project_owner(
        db,
        project_id,
        caller_id,
        "Only the Project Owner can add members.",
    )
    .await?;

    let role = roles::Entity::find()
        .filter(roles::Column::Name.eq(role_name))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound(format!("Role \"{role_name}\" not found.")))?;

    let existing = role_assignments::Entity::find()
        .filter(role_assignments::Column::ProjectId.eq(project_id))
        .filter(role_assignments::Column::UserId.eq(profile_id))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    if existing.is_some() {
        return Err(AppError::Conflict(
            "This user is already a member of the project.".into(),
        ));
    }

    role_assignments::ActiveModel {
        role_id: ActiveValue::Set(role.role_id),
        user_id: ActiveValue::Set(profile_id),
        project_id: ActiveValue::Set(project_id),
    }
    .insert(db)
    .await
    .map_err(|e| {
        if is_unique_violation(&e) {
            AppError::Conflict("This user is already a member of the project.".into())
        } else {
            AppError::Internal(format!("Failed to add member to project: {e}"))
        }
    })?;

    Ok(())
}

pub async fn remove_project_member(
    db: &DatabaseConnection,
    caller_id: Uuid,
    project_id: Uuid,
    profile_id: Uuid,
) -> AppResult<()> {
    authz::assert_project_owner(
        db,
        project_id,
        caller_id,
        "Only the Project Owner can remove members.",
    )
    .await?;

    if let Some(owner_role) = roles::Entity::find()
        .filter(roles::Column::Name.eq(PROJECT_OWNER_ROLE))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
    {
        let owners = role_assignments::Entity::find()
            .filter(role_assignments::Column::ProjectId.eq(project_id))
            .filter(role_assignments::Column::RoleId.eq(owner_role.role_id))
            .all(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
        let target_is_owner = owners.iter().any(|o| o.user_id == profile_id);
        if target_is_owner && owners.len() <= 1 {
            return Err(AppError::BadRequest(
                "Cannot remove the last Project Owner from the project.".into(),
            ));
        }
    }

    role_assignments::Entity::delete_many()
        .filter(role_assignments::Column::ProjectId.eq(project_id))
        .filter(role_assignments::Column::UserId.eq(profile_id))
        .exec(db)
        .await
        .map_err(|e| AppError::Internal(format!("Failed to remove member: {e}")))?;

    Ok(())
}
