use crate::authz;
use crate::repo::{
    auth_profile::get_dashboard_role, entity_to_ticket_status, issues::get_issue_stats, to_utc,
};
use chrono::{Datelike, Duration, TimeZone, Utc};
use domain::{
    ActivitySparklinesDto, AppError, AppResult, DashboardAssigneeDto, DashboardDataDto,
    DashboardRole, DashboardTicketDto, PROJECT_OWNER_ROLE, PendingContractDto,
    UpcomingDeadlinesDto, WeeklyVelocityDto, avatar_color, get_initials, risk_label,
    upcoming_summary, velocity_change,
};
use entity::{
    contracts, modules, phases, profiles, projects, role_assignments, roles, stages, tags,
    ticket_assigned, ticket_tags, tickets, workflows,
};
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, QueryOrder};
use std::collections::HashMap;
use uuid::Uuid;

pub async fn get_dashboard_data(
    db: &DatabaseConnection,
    user_id: Uuid,
) -> AppResult<DashboardDataDto> {
    let role = get_dashboard_role(db, user_id).await?;
    let profile = authz::get_active_profile(db, user_id).await?;

    let show_tickets = matches!(role, DashboardRole::Staff | DashboardRole::Owner);
    let show_contracts = matches!(role, DashboardRole::Client | DashboardRole::Owner);

    let (my_tickets, watched_tickets, sparklines, issue_stats) = if show_tickets {
        let assigned_links = ticket_assigned::Entity::find()
            .filter(ticket_assigned::Column::ProfileId.eq(user_id))
            .all(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
        let my_ids: Vec<Uuid> = assigned_links.iter().map(|a| a.ticket_id).collect();

        let my_rows = if my_ids.is_empty() {
            vec![]
        } else {
            tickets::Entity::find()
                .filter(tickets::Column::TicketId.is_in(my_ids))
                .filter(tickets::Column::IsDeleted.eq(false))
                .order_by_asc(tickets::Column::PlanEndAt)
                .all(db)
                .await
                .map_err(|e| AppError::Internal(e.to_string()))?
        };

        let watched_rows = tickets::Entity::find()
            .filter(tickets::Column::WatcherId.eq(user_id))
            .filter(tickets::Column::IsDeleted.eq(false))
            .order_by_asc(tickets::Column::PlanEndAt)
            .all(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;

        let sparklines = compute_activity_sparklines(&my_rows, Utc::now());
        let my_dtos = hydrate_dashboard_tickets(db, my_rows).await?;
        let watched_dtos = hydrate_dashboard_tickets(db, watched_rows).await?;
        let stats = get_issue_stats(db, user_id).await?;

        (my_dtos, watched_dtos, Some(sparklines), stats)
    } else {
        (vec![], vec![], None, None)
    };

    let contracts_dto = if show_contracts {
        load_my_contracts(db, user_id, profile.client_id).await?
    } else {
        vec![]
    };

    Ok(DashboardDataDto {
        role,
        my_tickets,
        watched_tickets,
        sparklines,
        issue_stats,
        contracts: contracts_dto,
    })
}

/// Computes Weekly Velocity, Risk Factor, and REAL distinct Today / This Week / This Month counts (Bug Fix #4).
pub fn compute_activity_sparklines(
    my_tickets: &[tickets::Model],
    now: chrono::DateTime<Utc>,
) -> ActivitySparklinesDto {
    let days_from_monday = now.weekday().num_days_from_monday() as i64;
    let today_start = Utc
        .with_ymd_and_hms(now.year(), now.month(), now.day(), 0, 0, 0)
        .unwrap();
    let end_of_today = today_start + Duration::days(1);
    let week_start = today_start - Duration::days(days_from_monday);
    let prev_week_start = week_start - Duration::days(7);
    let next_week_start = week_start + Duration::days(7);

    let mut daily = [0usize; 7];
    let mut this_week = 0usize;
    let mut last_week = 0usize;
    let mut active_count = 0usize;
    let mut overdue_count = 0usize;

    let mut today_count = 0usize;
    let mut this_week_count = 0usize;
    let mut this_month_count = 0usize;
    let in_7_days = now + Duration::days(7);
    let in_30_days = now + Duration::days(30);

    for t in my_tickets {
        let status = entity_to_ticket_status(&t.status);
        if status == domain::TicketStatus::Finished {
            if let Some(end) = t.actual_end_at.map(to_utc) {
                if end >= week_start && end < next_week_start {
                    this_week += 1;
                    let idx = end.weekday().num_days_from_monday() as usize;
                    if idx < 7 {
                        daily[idx] += 1;
                    }
                } else if end >= prev_week_start && end < week_start {
                    last_week += 1;
                }
            }
        } else {
            active_count += 1;
            let due = to_utc(t.plan_end_at);
            if due < now {
                overdue_count += 1;
            }
            if due < end_of_today {
                today_count += 1;
            }
            if due <= in_7_days {
                this_week_count += 1;
            }
            if due <= in_30_days {
                this_month_count += 1;
            }
        }
    }

    let (change, change_positive) = velocity_change(this_week, last_week);
    let (urgency_label, is_urgent) = upcoming_summary(this_week_count, today_count);

    ActivitySparklinesDto {
        weekly_velocity: WeeklyVelocityDto {
            value: this_week,
            change,
            change_positive,
            daily,
        },
        risk_factor: risk_label(overdue_count, active_count).to_string(),
        upcoming_deadlines: UpcomingDeadlinesDto {
            today_count,
            this_week_count,
            this_month_count,
            urgency_label: urgency_label.to_string(),
            is_urgent,
        },
    }
}

async fn hydrate_dashboard_tickets(
    db: &DatabaseConnection,
    rows: Vec<tickets::Model>,
) -> AppResult<Vec<DashboardTicketDto>> {
    if rows.is_empty() {
        return Ok(vec![]);
    }

    let ticket_ids: Vec<Uuid> = rows.iter().map(|t| t.ticket_id).collect();
    let wf_ids: Vec<Uuid> = rows.iter().map(|t| t.workflow_id).collect();

    let wf_rows = workflows::Entity::find()
        .filter(workflows::Column::WorkflowId.is_in(wf_ids))
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let mod_ids: Vec<Uuid> = wf_rows.iter().map(|w| w.module_id).collect();
    let mod_rows = if mod_ids.is_empty() {
        vec![]
    } else {
        modules::Entity::find()
            .filter(modules::Column::ModuleId.is_in(mod_ids))
            .all(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    };
    let phase_ids: Vec<Uuid> = mod_rows.iter().map(|m| m.phase_id).collect();
    let phase_rows = if phase_ids.is_empty() {
        vec![]
    } else {
        phases::Entity::find()
            .filter(phases::Column::PhaseId.is_in(phase_ids))
            .all(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    };
    let stage_ids: Vec<Uuid> = phase_rows.iter().map(|p| p.stage_id).collect();
    let stage_rows = if stage_ids.is_empty() {
        vec![]
    } else {
        stages::Entity::find()
            .filter(stages::Column::StageId.is_in(stage_ids))
            .all(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    };
    let proj_ids: Vec<Uuid> = stage_rows.iter().map(|s| s.project_id).collect();
    let proj_rows = if proj_ids.is_empty() {
        vec![]
    } else {
        projects::Entity::find()
            .filter(projects::Column::ProjectId.is_in(proj_ids))
            .all(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    };

    let proj_map: HashMap<Uuid, String> = proj_rows
        .into_iter()
        .map(|p| (p.project_id, p.name))
        .collect();
    let stage_proj: HashMap<Uuid, Uuid> = stage_rows
        .into_iter()
        .map(|s| (s.stage_id, s.project_id))
        .collect();
    let phase_stage: HashMap<Uuid, Uuid> = phase_rows
        .into_iter()
        .map(|p| (p.phase_id, p.stage_id))
        .collect();
    let mod_phase: HashMap<Uuid, Uuid> = mod_rows
        .into_iter()
        .map(|m| (m.module_id, m.phase_id))
        .collect();
    let wf_proj: HashMap<Uuid, Uuid> = wf_rows
        .into_iter()
        .filter_map(|w| {
            let ph = mod_phase.get(&w.module_id)?;
            let st = phase_stage.get(ph)?;
            let pr = stage_proj.get(st)?;
            Some((w.workflow_id, *pr))
        })
        .collect();

    // Load tags and assignees
    let ttags = ticket_tags::Entity::find()
        .filter(ticket_tags::Column::TicketId.is_in(ticket_ids.clone()))
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let all_tags = tags::Entity::find()
        .filter(tags::Column::IsDeleted.eq(false))
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let tag_map: HashMap<Uuid, (String, Option<String>)> = all_tags
        .into_iter()
        .map(|t| (t.tag_id, (t.name, t.color)))
        .collect();
    let mut first_tag: HashMap<Uuid, (String, Option<String>)> = HashMap::new();
    for tt in ttags {
        if let Some(val) = tag_map.get(&tt.tag_id) {
            first_tag.entry(tt.ticket_id).or_insert_with(|| val.clone());
        }
    }

    let ta_rows = ticket_assigned::Entity::find()
        .filter(ticket_assigned::Column::TicketId.is_in(ticket_ids))
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let mut pids: Vec<Uuid> = ta_rows.iter().map(|a| a.profile_id).collect();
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
    let prof_map: HashMap<Uuid, DashboardAssigneeDto> = profs
        .into_iter()
        .map(|p| {
            let full = format!("{} {}", p.first_name, p.last_name)
                .trim()
                .to_string();
            let id_str = p.profile_id.to_string();
            (
                p.profile_id,
                DashboardAssigneeDto {
                    profile_id: p.profile_id,
                    initials: get_initials(&full),
                    color: avatar_color(&id_str).to_string(),
                    full_name: full,
                },
            )
        })
        .collect();
    let mut assignees_by_ticket: HashMap<Uuid, Vec<DashboardAssigneeDto>> = HashMap::new();
    for ta in ta_rows {
        if let Some(a) = prof_map.get(&ta.profile_id) {
            assignees_by_ticket
                .entry(ta.ticket_id)
                .or_default()
                .push(a.clone());
        }
    }

    Ok(rows
        .into_iter()
        .filter_map(|t| {
            let project_id = *wf_proj.get(&t.workflow_id)?;
            let project_name = proj_map
                .get(&project_id)
                .cloned()
                .unwrap_or_else(|| "Project".to_string());
            let tag = first_tag.remove(&t.ticket_id);
            Some(DashboardTicketDto {
                ticket_id: t.ticket_id,
                name: t.name,
                project_id,
                project_name,
                workflow_id: t.workflow_id,
                status: entity_to_ticket_status(&t.status),
                tag_name: tag.as_ref().map(|(n, _)| n.clone()),
                tag_color: tag.and_then(|(_, c)| c),
                assignees: assignees_by_ticket.remove(&t.ticket_id).unwrap_or_default(),
                plan_end_at: to_utc(t.plan_end_at),
            })
        })
        .collect())
}

async fn load_my_contracts(
    db: &DatabaseConnection,
    user_id: Uuid,
    client_id: Option<Uuid>,
) -> AppResult<Vec<PendingContractDto>> {
    let contract_rows = if let Some(cid) = client_id {
        contracts::Entity::find()
            .filter(contracts::Column::ClientId.eq(cid))
            .filter(contracts::Column::IsDeleted.eq(false))
            .filter(contracts::Column::FilePath.is_not_null())
            .all(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    } else {
        let Some(owner_role) = roles::Entity::find()
            .filter(roles::Column::Name.eq(PROJECT_OWNER_ROLE))
            .one(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
        else {
            return Ok(vec![]);
        };
        let owned = role_assignments::Entity::find()
            .filter(role_assignments::Column::UserId.eq(user_id))
            .filter(role_assignments::Column::RoleId.eq(owner_role.role_id))
            .all(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
        let pids: Vec<Uuid> = owned.into_iter().map(|r| r.project_id).collect();
        if pids.is_empty() {
            return Ok(vec![]);
        }
        contracts::Entity::find()
            .filter(contracts::Column::ProjectId.is_in(pids))
            .filter(contracts::Column::IsDeleted.eq(false))
            .filter(contracts::Column::FilePath.is_not_null())
            .all(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    };

    let pids: Vec<Uuid> = contract_rows.iter().map(|c| c.project_id).collect();
    let projs = if pids.is_empty() {
        vec![]
    } else {
        projects::Entity::find()
            .filter(projects::Column::ProjectId.is_in(pids))
            .filter(projects::Column::IsDeleted.eq(false))
            .all(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    };
    let proj_map: HashMap<Uuid, String> =
        projs.into_iter().map(|p| (p.project_id, p.name)).collect();

    Ok(contract_rows
        .into_iter()
        .filter_map(|c| {
            let project_name = proj_map.get(&c.project_id)?.clone();
            let is_executed = c.client_signature.is_some() && c.project_owner_signature.is_some();
            Some(PendingContractDto {
                contract_id: c.contract_id,
                project_id: c.project_id,
                project_name,
                document_name: c
                    .contract_name
                    .unwrap_or_else(|| "Untitled Contract".to_string()),
                is_executed,
            })
        })
        .collect())
}
