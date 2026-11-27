use crate::authz;
use crate::repo::{
    domain_to_issue_urgency, entity_to_issue_status, entity_to_issue_urgency, to_fixed, to_utc,
};
use domain::{
    AppError, AppResult, IssueCreateInput, IssueDto, IssueStatsDto, IssueStepDto,
    first_validation_error,
};
use entity::{issue_steps, issues, profiles, tickets};
use garde::Validate;
use sea_orm::{
    ActiveModelTrait, ActiveValue, ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter,
    QueryOrder, TransactionTrait,
};
use std::collections::HashMap;
use uuid::Uuid;

pub async fn list_issues(
    db: &DatabaseConnection,
    user_id: Uuid,
    project_id: Uuid,
) -> AppResult<Vec<IssueDto>> {
    authz::assert_project_access(db, project_id, user_id).await?;

    let issue_rows = issues::Entity::find()
        .filter(issues::Column::ProjectId.eq(project_id))
        .order_by_desc(issues::Column::ReportedAt)
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    if issue_rows.is_empty() {
        return Ok(vec![]);
    }

    let issue_ids: Vec<Uuid> = issue_rows.iter().map(|i| i.issue_id).collect();
    let step_rows = issue_steps::Entity::find()
        .filter(issue_steps::Column::IssueId.is_in(issue_ids.clone()))
        .order_by_asc(issue_steps::Column::Number)
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let mut steps_by_issue: HashMap<Uuid, Vec<IssueStepDto>> = HashMap::new();
    for s in step_rows {
        steps_by_issue
            .entry(s.issue_id)
            .or_default()
            .push(IssueStepDto {
                number: s.number,
                step: s.step,
                image: s.image,
            });
    }

    let linked_tickets = tickets::Entity::find()
        .filter(tickets::Column::IssueId.is_in(issue_ids))
        .filter(tickets::Column::IsDeleted.eq(false))
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let mut ticket_by_issue: HashMap<Uuid, (Uuid, String)> = HashMap::new();
    for t in linked_tickets {
        if let Some(iid) = t.issue_id {
            ticket_by_issue.insert(iid, (t.ticket_id, t.name));
        }
    }

    let mut reporter_ids: Vec<Uuid> = issue_rows.iter().filter_map(|i| i.reported_by).collect();
    reporter_ids.sort();
    reporter_ids.dedup();
    let profs = if reporter_ids.is_empty() {
        vec![]
    } else {
        profiles::Entity::find()
            .filter(profiles::Column::ProfileId.is_in(reporter_ids))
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

    Ok(issue_rows
        .into_iter()
        .map(|i| {
            let linked = ticket_by_issue.get(&i.issue_id);
            IssueDto {
                issue_id: i.issue_id,
                project_id: i.project_id,
                name: i.name,
                issue_type: i.r#type,
                description: i.description,
                urgency: entity_to_issue_urgency(&i.urgency),
                system_environment: i.system_environment,
                time_of_error: i.time_of_error.map(to_utc),
                reported_by: i.reported_by,
                reporter_name: i
                    .reported_by
                    .and_then(|id| name_map.get(&id).cloned())
                    .unwrap_or_else(|| "Unknown".to_string()),
                reported_at: to_utc(i.reported_at),
                status: entity_to_issue_status(&i.status),
                linked_ticket_id: linked.map(|(id, _)| *id),
                linked_ticket_name: linked.map(|(_, name)| name.clone()),
                steps: steps_by_issue.remove(&i.issue_id).unwrap_or_default(),
            }
        })
        .collect())
}

pub async fn create_issue(
    db: &DatabaseConnection,
    supabase_url: &str,
    user_id: Uuid,
    input: IssueCreateInput,
) -> AppResult<Uuid> {
    authz::assert_project_access(db, input.project_id, user_id).await?;
    input
        .validate()
        .map_err(|e| AppError::Validation(first_validation_error(&e)))?;

    let step_images: Vec<String> = input.steps.iter().filter_map(|s| s.image.clone()).collect();
    crate::crypto::validate_storage_image_urls(&step_images, supabase_url)?;

    let stored_type = if input.issue_type == "other" {
        input.specific_type.trim().to_string()
    } else {
        input.issue_type.clone()
    };

    let txn = db
        .begin()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let desc = input.description.trim();
    let env = input.system_env.trim();
    let created = issues::ActiveModel {
        issue_id: ActiveValue::NotSet,
        name: ActiveValue::Set(input.name.trim().to_string()),
        r#type: ActiveValue::Set(stored_type),
        description: ActiveValue::Set(if desc.is_empty() {
            None
        } else {
            Some(desc.to_string())
        }),
        urgency: ActiveValue::Set(domain_to_issue_urgency(input.urgency)),
        system_environment: ActiveValue::Set(if env.is_empty() {
            None
        } else {
            Some(env.to_string())
        }),
        time_of_error: ActiveValue::Set(input.time_of_error.map(to_fixed)),
        project_id: ActiveValue::Set(input.project_id),
        reported_by: ActiveValue::Set(Some(user_id)),
        reported_at: ActiveValue::NotSet,
        status: ActiveValue::Set(entity::IssueStatus::Unlinked),
    }
    .insert(&txn)
    .await
    .map_err(|e| AppError::Internal(format!("Failed to report issue: {e}")))?;

    if input.issue_type != "feature_request" {
        let mut step_num = 1;
        for step in input.steps {
            let trimmed = step.description.trim();
            if trimmed.is_empty() && step.image.is_none() {
                continue;
            }
            issue_steps::ActiveModel {
                issue_id: ActiveValue::Set(created.issue_id),
                number: ActiveValue::Set(step_num),
                step: ActiveValue::Set(trimmed.to_string()),
                image: ActiveValue::Set(step.image),
            }
            .insert(&txn)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
            step_num += 1;
        }
    }

    txn.commit()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    Ok(created.issue_id)
}

/// System-wide issue stats (staff-only, returns None for clients).
pub async fn get_issue_stats(
    db: &DatabaseConnection,
    user_id: Uuid,
) -> AppResult<Option<IssueStatsDto>> {
    let profile = authz::get_active_profile(db, user_id).await?;
    if profile.client_id.is_some() {
        return Ok(None);
    }

    let all_issues = issues::Entity::find()
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let linked_tickets = tickets::Entity::find()
        .filter(tickets::Column::IssueId.is_not_null())
        .filter(tickets::Column::IsDeleted.eq(false))
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let linked_issue_ids: std::collections::HashSet<Uuid> = linked_tickets
        .into_iter()
        .filter_map(|t| t.issue_id)
        .collect();

    let mut high = 0;
    let mut medium = 0;
    let mut low = 0;
    let mut assigned = 0;
    let mut unassigned = 0;

    for issue in all_issues {
        match issue.urgency {
            entity::IssueUrgency::High => high += 1,
            entity::IssueUrgency::Medium => medium += 1,
            entity::IssueUrgency::Low => low += 1,
        }
        if linked_issue_ids.contains(&issue.issue_id)
            || issue.status != entity::IssueStatus::Unlinked
        {
            assigned += 1;
        } else {
            unassigned += 1;
        }
    }

    Ok(Some(IssueStatsDto {
        high,
        medium,
        low,
        assigned,
        unassigned,
    }))
}
