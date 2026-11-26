use crate::authz;
use crate::crypto::{generate_invite_code, hash_invite_code};
use crate::repo::is_unique_violation;
use domain::{
    AppError, AppResult, ClientCreateInput, ClientInviteResultDto, ClientSummaryDto,
    ClientTeamMemberDto, ClientUpdateInput, first_validation_error,
};
use entity::{clients, profiles};
use garde::Validate;
use sea_orm::{
    ActiveModelTrait, ActiveValue, ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter,
    QueryOrder,
};
use std::collections::HashMap;
use uuid::Uuid;

fn map_client(c: clients::Model, members: Vec<ClientTeamMemberDto>) -> ClientSummaryDto {
    ClientSummaryDto {
        client_id: c.client_id,
        client_name: c.client_name,
        tin: c.tin,
        billing_address: c.billing_address,
        email: c.email,
        phone: c.phone,
        has_invite_code: c.invite_code_hash.is_some(),
        members,
    }
}

pub async fn list_clients(
    db: &DatabaseConnection,
    caller_id: Uuid,
) -> AppResult<Vec<ClientSummaryDto>> {
    authz::assert_staff(db, caller_id).await?;

    let client_rows = clients::Entity::find()
        .filter(clients::Column::IsDeleted.eq(false))
        .order_by_asc(clients::Column::ClientName)
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let member_rows = profiles::Entity::find()
        .filter(profiles::Column::IsDeleted.eq(false))
        .filter(profiles::Column::ClientId.is_not_null())
        .order_by_asc(profiles::Column::FirstName)
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let mut by_client: HashMap<Uuid, Vec<ClientTeamMemberDto>> = HashMap::new();
    for m in member_rows {
        if let Some(cid) = m.client_id {
            by_client.entry(cid).or_default().push(ClientTeamMemberDto {
                profile_id: m.profile_id,
                first_name: m.first_name,
                last_name: m.last_name,
                email: m.email,
                phone: m.phone,
            });
        }
    }

    Ok(client_rows
        .into_iter()
        .map(|c| {
            let members = by_client.remove(&c.client_id).unwrap_or_default();
            map_client(c, members)
        })
        .collect())
}

pub async fn create_client(
    db: &DatabaseConnection,
    pepper: &str,
    caller_id: Uuid,
    input: ClientCreateInput,
) -> AppResult<ClientInviteResultDto> {
    authz::assert_global_owner(db, caller_id).await?;
    input
        .validate()
        .map_err(|e| AppError::Validation(first_validation_error(&e)))?;

    for _ in 0..3 {
        let code = generate_invite_code();
        let hash = hash_invite_code(&code, pepper);
        let active = clients::ActiveModel {
            client_id: ActiveValue::NotSet,
            client_name: ActiveValue::Set(input.client_name.trim().to_string()),
            tin: ActiveValue::Set(input.tin.trim().to_string()),
            billing_address: ActiveValue::Set(input.billing_address.trim().to_string()),
            is_deleted: ActiveValue::Set(false),
            deleted_at: ActiveValue::Set(None),
            email: ActiveValue::Set(input.email.trim().to_string()),
            phone: ActiveValue::Set(input.phone.trim().to_string()),
            invite_code_hash: ActiveValue::Set(Some(hash)),
        };

        match active.insert(db).await {
            Ok(model) => {
                return Ok(ClientInviteResultDto {
                    client: map_client(model, vec![]),
                    invite_code: code,
                });
            }
            Err(err) if is_unique_violation(&err) => {
                let msg = err.to_string();
                if msg.contains("invite_code_hash") {
                    continue;
                }
                return Err(AppError::Conflict(
                    "A client with this TIN already exists.".into(),
                ));
            }
            Err(e) => return Err(AppError::Internal(format!("Failed to create client: {e}"))),
        }
    }

    Err(AppError::Internal(
        "Failed to generate a unique invite code.".into(),
    ))
}

pub async fn update_client(
    db: &DatabaseConnection,
    caller_id: Uuid,
    input: ClientUpdateInput,
) -> AppResult<ClientSummaryDto> {
    authz::assert_global_owner(db, caller_id).await?;
    input
        .validate()
        .map_err(|e| AppError::Validation(first_validation_error(&e)))?;

    let existing = clients::Entity::find_by_id(input.client_id)
        .filter(clients::Column::IsDeleted.eq(false))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Client not found.".into()))?;

    let mut am: clients::ActiveModel = existing.into();
    am.client_name = ActiveValue::Set(input.client_name.trim().to_string());
    am.tin = ActiveValue::Set(input.tin.trim().to_string());
    am.billing_address = ActiveValue::Set(input.billing_address.trim().to_string());
    am.email = ActiveValue::Set(input.email.trim().to_string());
    am.phone = ActiveValue::Set(input.phone.trim().to_string());

    let updated = am.update(db).await.map_err(|e| {
        if is_unique_violation(&e) {
            AppError::Conflict("A client with this TIN already exists.".into())
        } else {
            AppError::Internal(format!("Failed to update client: {e}"))
        }
    })?;

    Ok(map_client(updated, vec![]))
}

pub async fn regenerate_client_invite_code(
    db: &DatabaseConnection,
    pepper: &str,
    caller_id: Uuid,
    client_id: Uuid,
) -> AppResult<ClientInviteResultDto> {
    authz::assert_global_owner(db, caller_id).await?;

    let existing = clients::Entity::find_by_id(client_id)
        .filter(clients::Column::IsDeleted.eq(false))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Client not found.".into()))?;

    for _ in 0..3 {
        let code = generate_invite_code();
        let hash = hash_invite_code(&code, pepper);
        let mut am: clients::ActiveModel = existing.clone().into();
        am.invite_code_hash = ActiveValue::Set(Some(hash));
        match am.update(db).await {
            Ok(updated) => {
                return Ok(ClientInviteResultDto {
                    client: map_client(updated, vec![]),
                    invite_code: code,
                });
            }
            Err(err) if is_unique_violation(&err) => continue,
            Err(e) => return Err(AppError::Internal(e.to_string())),
        }
    }

    Err(AppError::Internal(
        "Failed to generate a unique invite code.".into(),
    ))
}

pub async fn resolve_client_by_invite_code(
    db: &DatabaseConnection,
    pepper: &str,
    code: &str,
) -> AppResult<(Uuid, String)> {
    let trimmed = code.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation("Enter your invite code.".into()));
    }
    let hash = hash_invite_code(trimmed, pepper);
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
    Ok((client.client_id, client.client_name))
}
