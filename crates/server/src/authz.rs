use crate::state::SessionUser;
use domain::{AppError, AppResult, PROJECT_OWNER_ROLE};
use entity::{
    contracts, department, gates, modules, phases, profiles, role_assignments, roles, stages,
    tickets, variables, workflows,
};
use sea_orm::{ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct ProjectAccess {
    pub user_id: Uuid,
    pub is_client: bool,
    pub is_owner: bool,
}

pub fn assert_authenticated(session: Option<&SessionUser>) -> AppResult<Uuid> {
    session
        .map(|s| s.user_id)
        .ok_or_else(AppError::unauthorized)
}

pub async fn get_active_profile<C: ConnectionTrait>(
    db: &C,
    user_id: Uuid,
) -> AppResult<profiles::Model> {
    profiles::Entity::find_by_id(user_id)
        .filter(profiles::Column::IsDeleted.eq(false))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(format!("Failed to load profile: {e}")))?
        .ok_or_else(|| AppError::Forbidden("Profile not found.".into()))
}

pub async fn assert_staff<C: ConnectionTrait>(db: &C, user_id: Uuid) -> AppResult<profiles::Model> {
    let profile = get_active_profile(db, user_id).await?;
    if profile.client_id.is_some() {
        return Err(AppError::Forbidden(
            "Only staff members can perform this action.".into(),
        ));
    }
    Ok(profile)
}

pub async fn assert_global_owner<C: ConnectionTrait>(
    db: &C,
    user_id: Uuid,
) -> AppResult<profiles::Model> {
    let profile = get_active_profile(db, user_id).await?;
    if profile.client_id.is_some() {
        return Err(AppError::Forbidden(
            "Only the project owner can perform this action.".into(),
        ));
    }
    let Some(dept_id) = profile.department_id else {
        return Err(AppError::Forbidden(
            "Only the project owner can perform this action.".into(),
        ));
    };
    let dept = department::Entity::find_by_id(dept_id)
        .filter(department::Column::IsDeleted.eq(false))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    if dept.as_ref().map(|d| d.name.as_str()) != Some(PROJECT_OWNER_ROLE) {
        return Err(AppError::Forbidden(
            "Only the project owner can perform this action.".into(),
        ));
    }
    Ok(profile)
}

pub async fn is_project_owner<C: ConnectionTrait>(
    db: &C,
    project_id: Uuid,
    user_id: Uuid,
) -> AppResult<bool> {
    let Some(owner_role) = roles::Entity::find()
        .filter(roles::Column::Name.eq(PROJECT_OWNER_ROLE))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
    else {
        return Ok(false);
    };

    let assignment = role_assignments::Entity::find()
        .filter(role_assignments::Column::ProjectId.eq(project_id))
        .filter(role_assignments::Column::UserId.eq(user_id))
        .filter(role_assignments::Column::RoleId.eq(owner_role.role_id))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    Ok(assignment.is_some())
}

pub async fn has_role_assignment<C: ConnectionTrait>(
    db: &C,
    project_id: Uuid,
    user_id: Uuid,
) -> AppResult<bool> {
    let assignment = role_assignments::Entity::find()
        .filter(role_assignments::Column::ProjectId.eq(project_id))
        .filter(role_assignments::Column::UserId.eq(user_id))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    Ok(assignment.is_some())
}

/// Centralized project read/participate access check (Bug Fix #1):
/// Accepts BOTH `RoleAssignments` members AND client profiles whose `client_id`
/// matches the project's active `Contracts.client_id` (even if the client employee
/// signed up AFTER project creation!).
pub async fn assert_project_access<C: ConnectionTrait>(
    db: &C,
    project_id: Uuid,
    user_id: Uuid,
) -> AppResult<ProjectAccess> {
    let profile = get_active_profile(db, user_id).await?;
    let is_client = profile.client_id.is_some();

    if has_role_assignment(db, project_id, user_id).await? {
        let is_owner = !is_client && is_project_owner(db, project_id, user_id).await?;
        return Ok(ProjectAccess {
            user_id,
            is_client,
            is_owner,
        });
    }

    if let Some(client_id) = profile.client_id {
        let contract = contracts::Entity::find()
            .filter(contracts::Column::ProjectId.eq(project_id))
            .filter(contracts::Column::ClientId.eq(client_id))
            .filter(contracts::Column::IsDeleted.eq(false))
            .one(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
        if contract.is_some() {
            return Ok(ProjectAccess {
                user_id,
                is_client: true,
                is_owner: false,
            });
        }
    }

    Err(AppError::Forbidden(
        "You are not a member of this project.".into(),
    ))
}

/// Project-structure write guard: must be a role-assigned non-client member.
pub async fn assert_project_staff<C: ConnectionTrait>(
    db: &C,
    project_id: Uuid,
    user_id: Uuid,
) -> AppResult<()> {
    let profile = get_active_profile(db, user_id).await?;
    if profile.client_id.is_some() {
        return Err(AppError::Forbidden(
            "Clients cannot modify the project structure.".into(),
        ));
    }
    if !has_role_assignment(db, project_id, user_id).await? {
        return Err(AppError::Forbidden(
            "You are not a member of this project.".into(),
        ));
    }
    Ok(())
}

/// Project Owner write guard.
pub async fn assert_project_owner<C: ConnectionTrait>(
    db: &C,
    project_id: Uuid,
    user_id: Uuid,
    message: &str,
) -> AppResult<()> {
    let profile = get_active_profile(db, user_id).await?;
    if profile.client_id.is_some() || !is_project_owner(db, project_id, user_id).await? {
        return Err(AppError::Forbidden(message.to_string()));
    }
    Ok(())
}

/// Client-only project guard (stage gate approval/rejection, client contract signing).
pub async fn assert_project_client<C: ConnectionTrait>(
    db: &C,
    project_id: Uuid,
    user_id: Uuid,
    message: &str,
) -> AppResult<Uuid> {
    let profile = get_active_profile(db, user_id).await?;
    let Some(client_id) = profile.client_id else {
        return Err(AppError::Forbidden(message.to_string()));
    };
    let contract = contracts::Entity::find()
        .filter(contracts::Column::ProjectId.eq(project_id))
        .filter(contracts::Column::ClientId.eq(client_id))
        .filter(contracts::Column::IsDeleted.eq(false))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    if contract.is_none() {
        return Err(AppError::Forbidden(message.to_string()));
    }
    Ok(client_id)
}

// ── Parent project_id resolvers ───────────────────────────────────────────────

pub async fn resolve_stage_project<C: ConnectionTrait>(db: &C, stage_id: Uuid) -> AppResult<Uuid> {
    stages::Entity::find_by_id(stage_id)
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .map(|s| s.project_id)
        .ok_or_else(|| AppError::NotFound("Stage not found.".into()))
}

pub async fn resolve_phase_project<C: ConnectionTrait>(db: &C, phase_id: Uuid) -> AppResult<Uuid> {
    let phase = phases::Entity::find_by_id(phase_id)
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Phase not found.".into()))?;
    resolve_stage_project(db, phase.stage_id).await
}

pub async fn resolve_module_project<C: ConnectionTrait>(
    db: &C,
    module_id: Uuid,
) -> AppResult<Uuid> {
    let module = modules::Entity::find_by_id(module_id)
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Module not found.".into()))?;
    resolve_phase_project(db, module.phase_id).await
}

pub async fn resolve_workflow_project<C: ConnectionTrait>(
    db: &C,
    workflow_id: Uuid,
) -> AppResult<Uuid> {
    let wf = workflows::Entity::find_by_id(workflow_id)
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Workflow not found.".into()))?;
    resolve_module_project(db, wf.module_id).await
}

pub async fn resolve_ticket_project<C: ConnectionTrait>(
    db: &C,
    ticket_id: Uuid,
) -> AppResult<Uuid> {
    let ticket = tickets::Entity::find_by_id(ticket_id)
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Ticket not found.".into()))?;
    resolve_workflow_project(db, ticket.workflow_id).await
}

pub async fn resolve_gate_project<C: ConnectionTrait>(db: &C, gate_id: Uuid) -> AppResult<Uuid> {
    let gate = gates::Entity::find_by_id(gate_id)
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Gate not found.".into()))?;
    resolve_stage_project(db, gate.stage_id).await
}

pub async fn resolve_variable_project<C: ConnectionTrait>(
    db: &C,
    variable_id: Uuid,
) -> AppResult<Uuid> {
    variables::Entity::find_by_id(variable_id)
        .filter(variables::Column::IsDeleted.eq(false))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .map(|v| v.project_id)
        .ok_or_else(|| AppError::NotFound("Variable not found.".into()))
}
