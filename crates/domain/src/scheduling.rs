use crate::enums::TicketStatus;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchedulingDates {
    pub plan_start: Option<DateTime<Utc>>,
    pub plan_end: Option<DateTime<Utc>>,
    pub actual_start: Option<DateTime<Utc>>,
    pub actual_end: Option<DateTime<Utc>>,
}

pub fn has_valid_planned_range(
    plan_start: Option<DateTime<Utc>>,
    plan_end: Option<DateTime<Utc>>,
) -> bool {
    match (plan_start, plan_end) {
        (Some(s), Some(e)) => s <= e,
        _ => true,
    }
}

pub fn has_valid_actual_range(
    actual_start: Option<DateTime<Utc>>,
    actual_end: Option<DateTime<Utc>>,
) -> bool {
    match (actual_start, actual_end) {
        (Some(s), Some(e)) => s <= e,
        _ => true,
    }
}

pub fn is_chronology_valid(dates: &SchedulingDates) -> bool {
    has_valid_planned_range(dates.plan_start, dates.plan_end)
        && has_valid_actual_range(dates.actual_start, dates.actual_end)
}

pub fn earliest_date(dates: &SchedulingDates) -> Option<DateTime<Utc>> {
    [
        dates.plan_start,
        dates.plan_end,
        dates.actual_start,
        dates.actual_end,
    ]
    .into_iter()
    .flatten()
    .min()
}

pub fn latest_date(dates: &SchedulingDates) -> Option<DateTime<Utc>> {
    [
        dates.plan_start,
        dates.plan_end,
        dates.actual_start,
        dates.actual_end,
    ]
    .into_iter()
    .flatten()
    .max()
}

/// First stage's `actual_start_at`: null until both parties sign, then the later timestamp.
pub fn contract_signed_start(
    owner_signed_at: Option<DateTime<Utc>>,
    client_signed_at: Option<DateTime<Utc>>,
) -> Option<DateTime<Utc>> {
    match (owner_signed_at, client_signed_at) {
        (Some(o), Some(c)) => Some(o.max(c)),
        _ => None,
    }
}

/// Gate approval date transitions: sets current stage's `actual_end_at` and optionally the next stage's `actual_start_at`.
pub fn gate_approval_dates(
    approved_at: DateTime<Utc>,
    has_next_stage: bool,
) -> (DateTime<Utc>, Option<DateTime<Utc>>) {
    (approved_at, has_next_stage.then_some(approved_at))
}

#[derive(Debug, Clone, Copy)]
pub struct TicketRollupInput {
    pub status: TicketStatus,
    pub plan_start_at: Option<DateTime<Utc>>,
    pub plan_end_at: DateTime<Utc>,
    pub actual_start_at: Option<DateTime<Utc>>,
    pub actual_end_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Copy)]
pub struct ChildRollupInput {
    pub plan_start_at: Option<DateTime<Utc>>,
    pub plan_end_at: Option<DateTime<Utc>>,
    pub actual_start_at: Option<DateTime<Utc>>,
    pub actual_end_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RolledUpDates {
    pub plan_start_at: Option<DateTime<Utc>>,
    pub plan_end_at: Option<DateTime<Utc>>,
    pub actual_start_at: Option<DateTime<Utc>>,
    pub actual_end_at: Option<DateTime<Utc>>,
}

/// Roll up ticket dates onto their parent workflow.
pub fn rollup_workflow_dates(tickets: &[TicketRollupInput]) -> RolledUpDates {
    if tickets.is_empty() {
        return RolledUpDates::default();
    }
    let plan_start_at = tickets.iter().filter_map(|t| t.plan_start_at).min();
    let plan_end_at = tickets.iter().map(|t| t.plan_end_at).max();
    let actual_start_at = tickets
        .iter()
        .filter_map(|t| t.actual_start_at.or(t.plan_start_at))
        .min();
    let all_finished = tickets.iter().all(|t| t.status == TicketStatus::Finished);
    let actual_end_at = if all_finished {
        tickets.iter().filter_map(|t| t.actual_end_at).max()
    } else {
        None
    };
    RolledUpDates {
        plan_start_at,
        plan_end_at,
        actual_start_at,
        actual_end_at,
    }
}

/// Roll up workflow dates onto their parent module, or module dates onto their parent phase.
/// `actual_end_at` is only set when there is at least one child and every child has `actual_end_at`.
pub fn rollup_container_dates(children: &[ChildRollupInput]) -> RolledUpDates {
    let with_plan: Vec<&ChildRollupInput> = children
        .iter()
        .filter(|c| c.plan_start_at.is_some() && c.plan_end_at.is_some())
        .collect();
    if with_plan.is_empty() && children.is_empty() {
        return RolledUpDates::default();
    }
    let plan_start_at = with_plan.iter().filter_map(|c| c.plan_start_at).min();
    let plan_end_at = with_plan.iter().filter_map(|c| c.plan_end_at).max();
    let actual_start_at = children.iter().filter_map(|c| c.actual_start_at).min();
    let actual_end_at =
        if !children.is_empty() && children.iter().all(|c| c.actual_end_at.is_some()) {
            children.iter().filter_map(|c| c.actual_end_at).max()
        } else {
            None
        };
    RolledUpDates {
        plan_start_at,
        plan_end_at,
        actual_start_at,
        actual_end_at,
    }
}
