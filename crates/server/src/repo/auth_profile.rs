use crate::authz;
use crate::crypto::{generate_invite_code, hash_invite_code};
use crate::repo::{is_unique_violation, to_utc};
use chrono::{Duration, Utc};
use domain::{
    AppError, AppResult, DashboardRole, PROJECT_OWNER_ROLE, ProfileDto, StaffInviteResultDto,
    TeamMemberDto, resolve_dashboard_role,
};
use entity::{auth_users, clients, department, profiles, role_assignments, roles};
use sea_orm::{
    ActiveModelTrait, ActiveValue, ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter,
    QueryOrder,
};
use std::collections::HashMap;
use uuid::Uuid;

pub async fn get_profile_dto(db: &DatabaseConnection, user_id: Uuid) -> AppResult<ProfileDto> {
    let profile = profiles::Entity::find_by_id(user_id)
        .filter(profiles::Column::IsDeleted.eq(false))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Profile not found.".into()))?;

    let client_name = if let Some(cid) = profile.client_id {
        clients::Entity::find_by_id(cid)
            .filter(clients::Column::IsDeleted.eq(false))
            .one(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
            .map(|c| c.client_name)
    } else {
        None
    };

    let department_name = if let Some(did) = profile.department_id {
        department::Entity::find_by_id(did)
            .filter(department::Column::IsDeleted.eq(false))
            .one(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
            .map(|d| d.name)
    } else {
        None
    };

    Ok(ProfileDto {
        profile_id: profile.profile_id,
        first_name: profile.first_name,
        last_name: profile.last_name,
        email: profile.email,
        phone: profile.phone,
        job_title: profile.job_title,
        client_id: profile.client_id,
        client_name,
        department_id: profile.department_id,
        department_name,
    })
}

/// Guarded profile lookup by ID (Bug Fix #1: prevents cross-tenant IDOR).
pub async fn get_profile_by_id_guarded(
    db: &DatabaseConnection,
    caller_id: Uuid,
    target_id: Uuid,
) -> AppResult<ProfileDto> {
    if caller_id != target_id {
        // Staff may view profiles; clients may only view themselves.
        authz::assert_staff(db, caller_id).await?;
    }
    get_profile_dto(db, target_id).await
}

pub async fn email_exists(db: &DatabaseConnection, email: &str) -> AppResult<bool> {
    let existing = profiles::Entity::find()
        .filter(profiles::Column::Email.eq(email.trim()))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    Ok(existing.is_some())
}

pub async fn resolve_department_by_invite_code(
    db: &DatabaseConnection,
    pepper: &str,
    code: &str,
) -> AppResult<(Uuid, String)> {
    let hash = hash_invite_code(code, pepper);
    let dept = department::Entity::find()
        .filter(department::Column::InviteCodeHash.eq(hash))
        .filter(department::Column::IsDeleted.eq(false))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| {
            AppError::BadRequest(
                "Invalid invite code. Ask your project owner for the current code.".into(),
            )
        })?;
    Ok((dept.department_id, dept.name))
}

#[derive(Debug, Clone)]
pub struct CreateProfileParams {
    pub user_id: Uuid,
    pub is_authenticated_session: bool,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub phone: String,
    pub job_title: Option<String>,
    pub client_invite_code: Option<String>,
    pub department_invite_code: Option<String>,
}

/// Creates a 1:1 `public.Profiles` row for a newly signed-up Supabase user.
/// Verifies `auth.users` within a 15-minute window when email confirmation hasn't yielded a session yet.
pub async fn create_profile_for_signup(
    db: &DatabaseConnection,
    pepper: &str,
    params: CreateProfileParams,
) -> AppResult<ProfileDto> {
    let normalized_email = params.email.trim().to_lowercase();

    if !params.is_authenticated_session {
        let auth_user = auth_users::Entity::find_by_id(params.user_id)
            .one(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
            .ok_or_else(AppError::unauthorized)?;

        let auth_email = auth_user.email.unwrap_or_default().to_lowercase();
        let created_recently = auth_user
            .created_at
            .map(|t| Utc::now().signed_duration_since(to_utc(t)) <= Duration::minutes(15))
            .unwrap_or(false);

        if auth_email != normalized_email || !created_recently {
            return Err(AppError::unauthorized());
        }
    }

    let (client_id, department_id) = match (
        params.client_invite_code.as_deref(),
        params.department_invite_code.as_deref(),
    ) {
        (Some(code), _) => {
            let hash = hash_invite_code(code, pepper);
            let client = clients::Entity::find()
                .filter(clients::Column::InviteCodeHash.eq(hash))
                .filter(clients::Column::IsDeleted.eq(false))
                .one(db)
                .await
                .map_err(|e| AppError::Internal(e.to_string()))?
                .ok_or_else(|| {
                    AppError::BadRequest(
                        "Invalid invite code. Ask your project owner for the current code.".into(),
                    )
                })?;
            (Some(client.client_id), None)
        }
        (None, Some(code)) => {
            let hash = hash_invite_code(code, pepper);
            let dept = department::Entity::find()
                .filter(department::Column::InviteCodeHash.eq(hash))
                .filter(department::Column::IsDeleted.eq(false))
                .one(db)
                .await
                .map_err(|e| AppError::Internal(e.to_string()))?
                .ok_or_else(|| {
                    AppError::BadRequest(
                        "Invalid invite code. Ask your project owner for the current code.".into(),
                    )
                })?;
            (None, Some(dept.department_id))
        }
        (None, None) => {
            return Err(AppError::BadRequest(
                "An invite code is required to create an account.".into(),
            ));
        }
    };

    let active = profiles::ActiveModel {
        profile_id: ActiveValue::Set(params.user_id),
        image_id: ActiveValue::Set(None),
        client_id: ActiveValue::Set(client_id),
        department_id: ActiveValue::Set(department_id),
        email: ActiveValue::Set(params.email.trim().to_string()),
        phone: ActiveValue::Set(Some(params.phone.trim().to_string())),
        first_name: ActiveValue::Set(params.first_name.trim().to_string()),
        last_name: ActiveValue::Set(params.last_name.trim().to_string()),
        job_title: ActiveValue::Set(params.job_title.map(|s| s.trim().to_string())),
        is_deleted: ActiveValue::Set(false),
        deleted_at: ActiveValue::Set(None),
    };

    match active.insert(db).await {
        Ok(_) => get_profile_dto(db, params.user_id).await,
        Err(err) if is_unique_violation(&err) => {
            // Idempotent retry if profile already exists for this exact user_id & email
            if let Some(existing) = profiles::Entity::find_by_id(params.user_id)
                .one(db)
                .await
                .map_err(|e| AppError::Internal(e.to_string()))?
                && existing.email.to_lowercase() == normalized_email
            {
                if existing.client_id.is_none()
                    && existing.department_id.is_none()
                    && department_id.is_some()
                {
                    let mut am: profiles::ActiveModel = existing.into();
                    am.department_id = ActiveValue::Set(department_id);
                    am.update(db)
                        .await
                        .map_err(|e| AppError::Internal(e.to_string()))?;
                }
                return get_profile_dto(db, params.user_id).await;
            }
            Err(AppError::Conflict(
                "An account with this email or phone already exists.".into(),
            ))
        }
        Err(e) => Err(AppError::Internal(format!("Failed to create profile: {e}"))),
    }
}

/// Lists all internal staff profiles (`client_id IS NULL`) for `/team` (accessible to any signed-in user).
pub async fn list_team_profiles(
    db: &DatabaseConnection,
    _caller_id: Uuid,
) -> AppResult<Vec<TeamMemberDto>> {
    let rows = profiles::Entity::find()
        .filter(profiles::Column::IsDeleted.eq(false))
        .filter(profiles::Column::ClientId.is_null())
        .order_by_asc(profiles::Column::FirstName)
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

pub async fn generate_staff_invite_code(
    db: &DatabaseConnection,
    pepper: &str,
    caller_id: Uuid,
    department_name: &str,
) -> AppResult<StaffInviteResultDto> {
    authz::assert_global_owner(db, caller_id).await?;

    if department_name != "Project Team" && department_name != "Project Owner" {
        return Err(AppError::Validation(
            "Department must be Project Team or Project Owner.".into(),
        ));
    }

    let dept = department::Entity::find()
        .filter(department::Column::Name.eq(department_name))
        .filter(department::Column::IsDeleted.eq(false))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| {
            AppError::NotFound(format!("Department \"{department_name}\" not found."))
        })?;

    for _ in 0..3 {
        let code = generate_invite_code();
        let hash = hash_invite_code(&code, pepper);
        let mut am: department::ActiveModel = dept.clone().into();
        am.invite_code_hash = ActiveValue::Set(Some(hash));
        match am.update(db).await {
            Ok(_) => {
                return Ok(StaffInviteResultDto {
                    department: department_name.to_string(),
                    invite_code: code,
                });
            }
            Err(err) if is_unique_violation(&err) => continue,
            Err(e) => return Err(AppError::Internal(e.to_string())),
        }
    }

    Err(AppError::Internal(
        "Failed to generate unique invite code.".into(),
    ))
}

pub async fn get_dashboard_role(
    db: &DatabaseConnection,
    user_id: Uuid,
) -> AppResult<DashboardRole> {
    let profile = authz::get_active_profile(db, user_id).await?;
    if profile.client_id.is_some() {
        return Ok(DashboardRole::Client);
    }

    let Some(owner_role) = roles::Entity::find()
        .filter(roles::Column::Name.eq(PROJECT_OWNER_ROLE))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
    else {
        return Ok(DashboardRole::Staff);
    };

    let has_owner_assignment = role_assignments::Entity::find()
        .filter(role_assignments::Column::UserId.eq(user_id))
        .filter(role_assignments::Column::RoleId.eq(owner_role.role_id))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .is_some();

    Ok(resolve_dashboard_role(false, has_owner_assignment))
}
