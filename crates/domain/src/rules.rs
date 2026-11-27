use crate::enums::{
    CommentParentType, DashboardRole, GanttRowStatus, ImageParentType, IssueStatus, ProjectStatus,
    TicketStatus,
};
use chrono::{DateTime, Utc};
use uuid::Uuid;

/// Exact actual_start_at / actual_end_at patch when transitioning a ticket's status.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ActualDatePatch {
    /// `Some(Some(dt))` -> set to `dt`; `Some(None)` -> clear to `NULL`; `None` -> leave unchanged.
    pub actual_start_at: Option<Option<DateTime<Utc>>>,
    pub actual_end_at: Option<Option<DateTime<Utc>>>,
}

pub fn compute_actual_dates(
    old_status: TicketStatus,
    new_status: TicketStatus,
    now: DateTime<Utc>,
) -> ActualDatePatch {
    if old_status == new_status {
        return ActualDatePatch::default();
    }
    match (old_status, new_status) {
        (TicketStatus::Pending, TicketStatus::InProgress) => ActualDatePatch {
            actual_start_at: Some(Some(now)),
            actual_end_at: None,
        },
        (TicketStatus::Pending, TicketStatus::Finished) => ActualDatePatch {
            actual_start_at: Some(Some(now)),
            actual_end_at: Some(Some(now)),
        },
        (TicketStatus::InProgress, TicketStatus::Finished) => ActualDatePatch {
            actual_start_at: None,
            actual_end_at: Some(Some(now)),
        },
        (TicketStatus::InProgress, TicketStatus::Pending) => ActualDatePatch {
            actual_start_at: Some(None),
            actual_end_at: None,
        },
        (TicketStatus::Finished, TicketStatus::InProgress) => ActualDatePatch {
            actual_start_at: None,
            actual_end_at: Some(None),
        },
        (TicketStatus::Finished, TicketStatus::Pending) => ActualDatePatch {
            actual_start_at: Some(None),
            actual_end_at: Some(None),
        },
        _ => ActualDatePatch::default(),
    }
}

/// 1-to-1 Issue <-> Ticket status rule.
pub fn derive_issue_status(ticket_status: Option<TicketStatus>) -> IssueStatus {
    match ticket_status {
        None => IssueStatus::Unlinked,
        Some(TicketStatus::Finished) => IssueStatus::Resolved,
        Some(TicketStatus::Pending | TicketStatus::InProgress) => IssueStatus::Linked,
    }
}

/// Soft-deleting a FINISHED ticket keeps its issue link (RESOLVED); PENDING/IN_PROGRESS releases it.
pub fn should_keep_link_on_delete(ticket_status: TicketStatus) -> bool {
    ticket_status == TicketStatus::Finished
}

/// Next gate number: max(existing non-null) + 1, or 1 when empty.
pub fn derive_next_gate_number(numbers: &[Option<i32>]) -> i32 {
    numbers.iter().flatten().copied().max().unwrap_or(0) + 1
}

/// Comment attachment ImageParentType mirrors CommentParentType.
pub fn image_parent_type_for(parent_type: CommentParentType) -> ImageParentType {
    match parent_type {
        CommentParentType::GateComment => ImageParentType::GateComment,
        CommentParentType::TicketComment => ImageParentType::TicketComment,
    }
}

/// Stage gate may only be decided when all phases under the stage are finished (vacuously true when 0 phases).
pub fn all_phases_finished(actual_ends: &[Option<DateTime<Utc>>]) -> bool {
    actual_ends.iter().all(|end| end.is_some())
}

/// Next stage number: max(existing non-null) + 1, or 1 when empty.
pub fn next_stage_number(numbers: &[Option<i32>]) -> i32 {
    numbers.iter().flatten().copied().max().unwrap_or(0) + 1
}

/// Project status computation matching legacy projectStatus.ts.
pub fn compute_project_status(
    contract_signed: bool,
    total_stages: usize,
    finished_stages: usize,
) -> ProjectStatus {
    if contract_signed && total_stages > 0 && finished_stages == total_stages {
        ProjectStatus::Completed
    } else if contract_signed {
        ProjectStatus::Active
    } else {
        ProjectStatus::Pending
    }
}

pub fn resolve_dashboard_role(is_client: bool, is_owner: bool) -> DashboardRole {
    if is_client {
        DashboardRole::Client
    } else if is_owner {
        DashboardRole::Owner
    } else {
        DashboardRole::Staff
    }
}

/// Contract signature initials: first letter of first and last word uppercased ("" if empty).
pub fn derive_initials(full_name: &str) -> String {
    let parts: Vec<&str> = full_name.split_whitespace().collect();
    if parts.is_empty() {
        return String::new();
    }
    let first = parts[0]
        .chars()
        .next()
        .map(|c| c.to_ascii_uppercase())
        .unwrap_or_default();
    if parts.len() > 1 {
        let last = parts[parts.len() - 1]
            .chars()
            .next()
            .map(|c| c.to_ascii_uppercase())
            .unwrap_or_default();
        format!("{first}{last}")
    } else {
        first.to_string()
    }
}

/// Avatar initials: first letter of up to 2 words uppercased, fallback "?".
pub fn get_initials(name: &str) -> String {
    let out: String = name
        .split_whitespace()
        .take(2)
        .filter_map(|w| w.chars().next())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if out.is_empty() { "?".to_string() } else { out }
}

pub fn ticket_code(id: Uuid) -> String {
    id.to_string()
        .chars()
        .take(8)
        .collect::<String>()
        .to_uppercase()
}

pub fn derive_gantt_row_status(
    actual_start: Option<DateTime<Utc>>,
    actual_end: Option<DateTime<Utc>>,
) -> GanttRowStatus {
    if actual_end.is_some() {
        GanttRowStatus::Completed
    } else if actual_start.is_some() {
        GanttRowStatus::InProgress
    } else {
        GanttRowStatus::Upcoming
    }
}

pub fn risk_label(overdue_count: usize, active_count: usize) -> &'static str {
    if active_count == 0 || overdue_count == 0 {
        "Low"
    } else if (overdue_count as f64 / active_count as f64) >= 0.5 {
        "High"
    } else {
        "Medium"
    }
}

pub fn velocity_change(this_week: usize, last_week: usize) -> (String, bool) {
    if last_week == 0 {
        ("—".to_string(), this_week > 0)
    } else {
        let diff = this_week as f64 - last_week as f64;
        let pct = ((diff / last_week as f64) * 100.0).round() as i64;
        if pct >= 0 {
            (format!("+{pct}%"), true)
        } else {
            (format!("{pct}%"), false)
        }
    }
}

pub fn upcoming_summary(week_count: usize, today_count: usize) -> (&'static str, bool) {
    if today_count > 0 {
        ("Today", true)
    } else if week_count > 0 {
        ("Due soon", false)
    } else {
        ("All clear", false)
    }
}

pub fn bug_type_label(raw: &str) -> String {
    match raw {
        "feature_request" => "Feature Request".to_string(),
        "deadlinks" => "Deadlinks".to_string(),
        "missing_fields" => "Missing Fields".to_string(),
        "not_saving" => "Not Saving to Database".to_string(),
        "slow_loading" => "Slow Loading".to_string(),
        "other" => "Other".to_string(),
        other => other.to_string(),
    }
}

pub fn format_tin(raw: &str) -> String {
    let digits: String = raw
        .chars()
        .filter(|c| c.is_ascii_digit())
        .take(12)
        .collect();
    let mut out = String::with_capacity(15);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push('-');
        }
        out.push(ch);
    }
    out
}

pub const COUNTRY_CODES: [(&str, &str, &str); 14] = [
    ("US", "United States", "+1"),
    ("PH", "Philippines", "+63"),
    ("GB", "United Kingdom", "+44"),
    ("CA", "Canada", "+1"),
    ("AU", "Australia", "+61"),
    ("SG", "Singapore", "+65"),
    ("JP", "Japan", "+81"),
    ("DE", "Germany", "+49"),
    ("FR", "France", "+33"),
    ("IN", "India", "+91"),
    ("AE", "United Arab Emirates", "+971"),
    ("NZ", "New Zealand", "+64"),
    ("MY", "Malaysia", "+60"),
    ("KR", "South Korea", "+82"),
];

/// Parses an E.164 or space-separated phone number into `(dial_code, local_number)`.
/// Matches longest known dial prefix first (e.g. `+971`, `+63` before `+1`).
/// Unknown `+...` prefixes are preserved untouched in the local part so they are never overwritten to `+1`.
pub fn parse_phone_number(raw: &str) -> (&'static str, String) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return ("+1", String::new());
    }
    if trimmed.starts_with('+') {
        let mut best: Option<&'static str> = None;
        for &(_, _, dial) in &COUNTRY_CODES {
            if trimmed.starts_with(dial) && best.is_none_or(|prev| dial.len() > prev.len()) {
                let rest = &trimmed[dial.len()..];
                if rest.is_empty()
                    || rest.starts_with(' ')
                    || rest.starts_with('-')
                    || rest.starts_with('(')
                    || rest.chars().next().is_some_and(|c| c.is_ascii_digit())
                {
                    best = Some(dial);
                }
            }
        }
        if let Some(dial) = best {
            let rest = trimmed[dial.len()..].trim_start().to_string();
            return (dial, rest);
        }
        return ("+1", trimmed.to_string());
    }
    ("+1", trimmed.to_string())
}
