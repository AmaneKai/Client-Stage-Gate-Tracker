use crate::authz;
use crate::repo::{domain_to_variable_type, entity_to_variable_type, to_fixed, to_utc};
use chrono::Utc;
use domain::{
    AppError, AppResult, VariableCreateInput, VariableDto, VariableUpdateInput,
    first_validation_error,
};
use entity::variables;
use garde::Validate;
use sea_orm::{
    ActiveModelTrait, ActiveValue, ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter,
    QueryOrder,
};
use uuid::Uuid;

/// Lists project variables. Client viewers ONLY receive `client_visible = true` rows
/// and NEVER receive `notes_team` over the wire (`None`).
pub async fn list_variables(
    db: &DatabaseConnection,
    user_id: Uuid,
    project_id: Uuid,
) -> AppResult<Vec<VariableDto>> {
    let access = authz::assert_project_access(db, project_id, user_id).await?;

    let mut q = variables::Entity::find()
        .filter(variables::Column::ProjectId.eq(project_id))
        .filter(variables::Column::IsDeleted.eq(false));

    if access.is_client {
        q = q.filter(variables::Column::ClientVisible.eq(true));
    }

    let rows = q
        .order_by_asc(variables::Column::Name)
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    Ok(rows
        .into_iter()
        .map(|v| VariableDto {
            variable_id: v.variable_id,
            project_id: v.project_id,
            name: v.name,
            var_type: entity_to_variable_type(&v.r#type),
            value: v.value,
            client_visible: v.client_visible,
            notes_team: if access.is_client {
                None
            } else {
                Some(v.notes_team)
            },
            notes_client: v.notes_client,
            created_at: to_utc(v.created_at),
        })
        .collect())
}

pub async fn create_variable(
    db: &DatabaseConnection,
    user_id: Uuid,
    input: VariableCreateInput,
) -> AppResult<VariableDto> {
    authz::assert_project_staff(db, input.project_id, user_id).await?;
    input
        .validate()
        .map_err(|e| AppError::Validation(first_validation_error(&e)))?;

    let created = variables::ActiveModel {
        variable_id: ActiveValue::NotSet,
        project_id: ActiveValue::Set(input.project_id),
        name: ActiveValue::Set(input.name.trim().to_string()),
        r#type: ActiveValue::Set(domain_to_variable_type(input.var_type)),
        value: ActiveValue::Set(input.value.trim().to_string()),
        client_visible: ActiveValue::Set(false),
        notes_team: ActiveValue::Set(input.notes_team.trim().to_string()),
        notes_client: ActiveValue::Set(input.notes_client.trim().to_string()),
        created_at: ActiveValue::NotSet,
        is_deleted: ActiveValue::Set(false),
        deleted_at: ActiveValue::Set(None),
    }
    .insert(db)
    .await
    .map_err(|e| AppError::Internal(format!("Failed to add variable: {e}")))?;

    Ok(VariableDto {
        variable_id: created.variable_id,
        project_id: created.project_id,
        name: created.name,
        var_type: entity_to_variable_type(&created.r#type),
        value: created.value,
        client_visible: created.client_visible,
        notes_team: Some(created.notes_team),
        notes_client: created.notes_client,
        created_at: to_utc(created.created_at),
    })
}

pub async fn update_variable(
    db: &DatabaseConnection,
    user_id: Uuid,
    input: VariableUpdateInput,
) -> AppResult<VariableDto> {
    let project_id = authz::resolve_variable_project(db, input.variable_id).await?;
    authz::assert_project_staff(db, project_id, user_id).await?;
    input
        .validate()
        .map_err(|e| AppError::Validation(first_validation_error(&e)))?;

    let existing = variables::Entity::find_by_id(input.variable_id)
        .filter(variables::Column::IsDeleted.eq(false))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Variable not found.".into()))?;

    let mut am: variables::ActiveModel = existing.into();
    am.name = ActiveValue::Set(input.name.trim().to_string());
    am.r#type = ActiveValue::Set(domain_to_variable_type(input.var_type));
    am.value = ActiveValue::Set(input.value.trim().to_string());
    am.notes_team = ActiveValue::Set(input.notes_team.trim().to_string());
    am.notes_client = ActiveValue::Set(input.notes_client.trim().to_string());

    let updated = am
        .update(db)
        .await
        .map_err(|e| AppError::Internal(format!("Failed to update variable: {e}")))?;

    Ok(VariableDto {
        variable_id: updated.variable_id,
        project_id: updated.project_id,
        name: updated.name,
        var_type: entity_to_variable_type(&updated.r#type),
        value: updated.value,
        client_visible: updated.client_visible,
        notes_team: Some(updated.notes_team),
        notes_client: updated.notes_client,
        created_at: to_utc(updated.created_at),
    })
}

pub async fn toggle_variable_visibility(
    db: &DatabaseConnection,
    user_id: Uuid,
    variable_id: Uuid,
    client_visible: bool,
) -> AppResult<()> {
    let project_id = authz::resolve_variable_project(db, variable_id).await?;
    authz::assert_project_staff(db, project_id, user_id).await?;

    let existing = variables::Entity::find_by_id(variable_id)
        .filter(variables::Column::IsDeleted.eq(false))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Variable not found.".into()))?;

    let mut am: variables::ActiveModel = existing.into();
    am.client_visible = ActiveValue::Set(client_visible);
    am.update(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    Ok(())
}

pub async fn soft_delete_variable(
    db: &DatabaseConnection,
    user_id: Uuid,
    variable_id: Uuid,
) -> AppResult<()> {
    let project_id = authz::resolve_variable_project(db, variable_id).await?;
    authz::assert_project_staff(db, project_id, user_id).await?;

    let existing = variables::Entity::find_by_id(variable_id)
        .filter(variables::Column::IsDeleted.eq(false))
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Variable not found.".into()))?;

    let mut am: variables::ActiveModel = existing.into();
    am.is_deleted = ActiveValue::Set(true);
    am.deleted_at = ActiveValue::Set(Some(to_fixed(Utc::now())));
    am.update(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    Ok(())
}
