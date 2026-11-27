use crate::authz;
use crate::repo::{to_fixed, to_utc};
use crate::supabase::SupabaseClient;
use chrono::Utc;
use domain::{
    AppError, AppResult, ContractDetailDto, ContractRole, PROJECT_OWNER_ROLE, SignatoryDto,
    contract_signed_start, derive_initials,
};
use entity::{clients, contracts, profiles, projects, role_assignments, roles, stages};
use sea_orm::{
    ActiveModelTrait, ActiveValue, ColumnTrait, ConnectionTrait, DatabaseBackend,
    DatabaseConnection, EntityTrait, QueryFilter, Statement, TransactionTrait,
};
use uuid::Uuid;

pub async fn get_contract_file_path(
    db: &DatabaseConnection,
    project_id: Uuid,
) -> AppResult<Option<String>> {
    let contract = contracts::Entity::find()
        .filter(contracts::Column::ProjectId.eq(project_id))
        .filter(contracts::Column::IsDeleted.eq(false))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    Ok(contract.and_then(|c| c.file_path))
}

/// Guarded contract details with real Owner + Client signatories (Bug Fix #1 & #2).
pub async fn get_contract_detail(
    db: &DatabaseConnection,
    user_id: Uuid,
    project_id: Uuid,
) -> AppResult<ContractDetailDto> {
    let access = authz::assert_project_access(db, project_id, user_id).await?;
    let profile = authz::get_active_profile(db, user_id).await?;

    let project = projects::Entity::find_by_id(project_id)
        .filter(projects::Column::IsDeleted.eq(false))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Project not found.".into()))?;

    let contract = contracts::Entity::find()
        .filter(contracts::Column::ProjectId.eq(project_id))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Contract not found for this project.".into()))?;

    let client = clients::Entity::find_by_id(contract.client_id)
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let client_name = client
        .map(|c| c.client_name)
        .unwrap_or_else(|| "Client".to_string());

    // Resolve Project Owner profile name
    let owner_name = if let Some(owner_role) = roles::Entity::find()
        .filter(roles::Column::Name.eq(PROJECT_OWNER_ROLE))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
    {
        if let Some(ra) = role_assignments::Entity::find()
            .filter(role_assignments::Column::ProjectId.eq(project_id))
            .filter(role_assignments::Column::RoleId.eq(owner_role.role_id))
            .one(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
        {
            profiles::Entity::find_by_id(ra.user_id)
                .filter(profiles::Column::IsDeleted.eq(false))
                .one(db)
                .await
                .map_err(|e| AppError::Internal(e.to_string()))?
                .map(|p| {
                    format!("{} {}", p.first_name, p.last_name)
                        .trim()
                        .to_string()
                })
                .unwrap_or_else(|| "Project Owner".to_string())
        } else {
            "Project Owner".to_string()
        }
    } else {
        "Project Owner".to_string()
    };

    let viewer_role = if access.is_owner {
        Some(ContractRole::Owner)
    } else if profile.client_id == Some(contract.client_id) {
        Some(ContractRole::Client)
    } else {
        None
    };

    let active_file_path = if contract.is_deleted {
        None
    } else {
        contract.file_path.clone()
    };
    let active_contract_name = if contract.is_deleted {
        None
    } else {
        contract.contract_name.clone()
    };
    let pdf_url = active_file_path
        .as_ref()
        .map(|_| format!("/api/contracts/{project_id}/pdf"));

    let owner_signed_at = if contract.is_deleted {
        None
    } else {
        contract.project_owner_signed_at.map(to_utc)
    };
    let client_signed_at = if contract.is_deleted {
        None
    } else {
        contract.client_signed_at.map(to_utc)
    };
    let executed_at = contract_signed_start(owner_signed_at, client_signed_at);

    Ok(ContractDetailDto {
        contract_id: contract.contract_id,
        project_id,
        project_name: project.name,
        client_id: contract.client_id,
        client_name: client_name.clone(),
        contract_name: active_contract_name,
        file_path: active_file_path,
        pdf_url,
        viewer_role,
        is_owner: access.is_owner,
        owner_signatory: SignatoryDto {
            role: ContractRole::Owner,
            role_label: "Project Owner".to_string(),
            party_name: owner_name,
            signed_name: if contract.is_deleted {
                None
            } else {
                contract.project_owner_signature
            },
            initials: if contract.is_deleted {
                None
            } else {
                contract.project_owner_initials
            },
            signed_at: owner_signed_at,
        },
        client_signatory: SignatoryDto {
            role: ContractRole::Client,
            role_label: "Client".to_string(),
            party_name: client_name,
            signed_name: if contract.is_deleted {
                None
            } else {
                contract.client_signature
            },
            initials: if contract.is_deleted {
                None
            } else {
                contract.client_initials
            },
            signed_at: client_signed_at,
        },
        executed_at,
    })
}

pub fn is_safe_contract_path(project_id: Uuid, path: &str) -> bool {
    let prefix = format!("{project_id}/");
    path.starts_with(&prefix) && path.ends_with(".pdf") && !path[prefix.len()..].contains('/')
}

/// Persists uploaded contract metadata inside a transaction, restores a soft-deleted row if needed,
/// clears signatures, reverts project status to `Pending`, and returns `(detail_json, previous_file_path)`.
pub async fn record_uploaded_contract(
    db: &DatabaseConnection,
    project_id: Uuid,
    contract_name: &str,
    file_path: &str,
) -> AppResult<(serde_json::Value, Option<String>)> {
    let txn = db
        .begin()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let existing = contracts::Entity::find()
        .filter(contracts::Column::ProjectId.eq(project_id))
        .one(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Contract row not found for this project.".into()))?;

    let previous_file_path = existing.file_path.clone();

    let mut am: contracts::ActiveModel = existing.into();
    am.is_deleted = ActiveValue::Set(false);
    am.deleted_at = ActiveValue::Set(None);
    am.contract_name = ActiveValue::Set(Some(contract_name.to_string()));
    am.file_path = ActiveValue::Set(Some(file_path.to_string()));
    am.project_owner_signature = ActiveValue::Set(None);
    am.project_owner_initials = ActiveValue::Set(None);
    am.project_owner_signed_at = ActiveValue::Set(None);
    am.client_signature = ActiveValue::Set(None);
    am.client_initials = ActiveValue::Set(None);
    am.client_signed_at = ActiveValue::Set(None);

    let updated = am.update(&txn).await.map_err(|e| {
        if crate::repo::is_unique_violation(&e) {
            AppError::Conflict("A contract with this name already exists.".into())
        } else {
            AppError::Internal(format!("Failed to save contract metadata: {e}"))
        }
    })?;

    if previous_file_path.is_some()
        && let Some(proj) = projects::Entity::find_by_id(project_id)
            .one(&txn)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    {
        let mut pam: projects::ActiveModel = proj.into();
        pam.status = ActiveValue::Set(entity::ProjectStatus::Pending);
        pam.update(&txn)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
    }

    txn.commit()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    Ok((
        serde_json::json!({
            "contract_id": updated.contract_id,
            "contract_name": updated.contract_name,
            "file_path": updated.file_path,
        }),
        previous_file_path,
    ))
}

pub async fn delete_contract(
    db: &DatabaseConnection,
    supabase: &SupabaseClient,
    user_id: Uuid,
    project_id: Uuid,
) -> AppResult<()> {
    authz::assert_project_owner(
        db,
        project_id,
        user_id,
        "Only the Project Owner can delete the contract.",
    )
    .await?;

    let txn = db
        .begin()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let contract = contracts::Entity::find()
        .filter(contracts::Column::ProjectId.eq(project_id))
        .one(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Contract not found.".into()))?;

    let stored_path = contract.file_path.clone();
    if let Some(ref path) = stored_path
        && !is_safe_contract_path(project_id, path)
    {
        return Err(AppError::BadRequest(
            "Invalid file path for this project.".into(),
        ));
    }

    // Preserve `is_deleted = false` so `Contracts.client_id` continues linking the project to its client.
    let mut am: contracts::ActiveModel = contract.into();
    am.is_deleted = ActiveValue::Set(false);
    am.deleted_at = ActiveValue::Set(None);
    am.file_path = ActiveValue::Set(None);
    am.contract_name = ActiveValue::Set(None);
    am.client_signature = ActiveValue::Set(None);
    am.client_initials = ActiveValue::Set(None);
    am.client_signed_at = ActiveValue::Set(None);
    am.project_owner_signature = ActiveValue::Set(None);
    am.project_owner_initials = ActiveValue::Set(None);
    am.project_owner_signed_at = ActiveValue::Set(None);
    am.update(&txn)
        .await
        .map_err(|e| AppError::Internal(format!("Failed to delete contract: {e}")))?;

    if let Some(proj) = projects::Entity::find_by_id(project_id)
        .one(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
    {
        let mut pam: projects::ActiveModel = proj.into();
        pam.status = ActiveValue::Set(entity::ProjectStatus::Pending);
        pam.update(&txn)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to update project status: {e}")))?;
    }

    txn.commit()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    if let Some(path) = stored_path {
        let _ = supabase.delete_objects("contracts", &[path]).await;
    }

    Ok(())
}

/// Dual contract approval with `SELECT ... FOR UPDATE` row locking in a SeaORM transaction (Bug Fix #2).
pub async fn approve_contract(
    db: &DatabaseConnection,
    user_id: Uuid,
    project_id: Uuid,
    role: ContractRole,
) -> AppResult<()> {
    match role {
        ContractRole::Owner => {
            authz::assert_project_owner(
                db,
                project_id,
                user_id,
                "Only the Project Owner can approve the contract.",
            )
            .await?;
        }
        ContractRole::Client => {
            authz::assert_project_client(
                db,
                project_id,
                user_id,
                "Only the project's client can approve the contract.",
            )
            .await?;
        }
    }

    let profile = authz::get_active_profile(db, user_id).await?;
    let full_name = format!("{} {}", profile.first_name, profile.last_name)
        .trim()
        .to_string();
    let initials = derive_initials(&full_name);

    let txn = db
        .begin()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    // Row-level lock to serialize concurrent dual-approvals
    txn.execute(Statement::from_sql_and_values(
        DatabaseBackend::Postgres,
        r#"SELECT "contract_id" FROM "public"."Contracts" WHERE "project_id" = $1 FOR UPDATE"#,
        [project_id.into()],
    ))
    .await
    .map_err(|e| AppError::Internal(e.to_string()))?;

    let contract = contracts::Entity::find()
        .filter(contracts::Column::ProjectId.eq(project_id))
        .filter(contracts::Column::IsDeleted.eq(false))
        .one(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("No active contract found for this project.".into()))?;

    if contract.file_path.is_none() {
        return Err(AppError::BadRequest(
            "This project does not have a uploaded contract file.".into(),
        ));
    }

    let now = Utc::now();
    let mut owner_signed_at = contract.project_owner_signed_at.map(to_utc);
    let mut client_signed_at = contract.client_signed_at.map(to_utc);

    let mut am: contracts::ActiveModel = contract.into();
    match role {
        ContractRole::Owner => {
            let dt = owner_signed_at.unwrap_or(now);
            owner_signed_at = Some(dt);
            am.project_owner_signature = ActiveValue::Set(Some(full_name));
            am.project_owner_initials = ActiveValue::Set(Some(initials));
            am.project_owner_signed_at = ActiveValue::Set(Some(to_fixed(dt)));
        }
        ContractRole::Client => {
            let dt = client_signed_at.unwrap_or(now);
            client_signed_at = Some(dt);
            am.client_signature = ActiveValue::Set(Some(full_name));
            am.client_initials = ActiveValue::Set(Some(initials));
            am.client_signed_at = ActiveValue::Set(Some(to_fixed(dt)));
        }
    }
    am.update(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    if let Some(start_dt) = contract_signed_start(owner_signed_at, client_signed_at) {
        if let Some(first_stage) = stages::Entity::find()
            .filter(stages::Column::ProjectId.eq(project_id))
            .filter(stages::Column::Number.eq(1))
            .filter(stages::Column::IsDeleted.eq(false))
            .one(&txn)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
            && first_stage.actual_start_at.is_none()
        {
            let mut sam: stages::ActiveModel = first_stage.into();
            sam.actual_start_at = ActiveValue::Set(Some(to_fixed(start_dt)));
            sam.update(&txn)
                .await
                .map_err(|e| AppError::Internal(e.to_string()))?;
        }
        if let Some(proj) = projects::Entity::find_by_id(project_id)
            .one(&txn)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
        {
            let is_pending = proj.status == entity::ProjectStatus::Pending;
            let missing_start = proj.actual_start_at.is_none();
            let mut pam: projects::ActiveModel = proj.into();
            if is_pending {
                pam.status = ActiveValue::Set(entity::ProjectStatus::Active);
            }
            if missing_start {
                pam.actual_start_at = ActiveValue::Set(Some(to_fixed(start_dt)));
            }
            pam.update(&txn)
                .await
                .map_err(|e| AppError::Internal(e.to_string()))?;
        }
    }

    txn.commit()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))
}
