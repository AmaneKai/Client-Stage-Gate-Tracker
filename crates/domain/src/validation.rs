use crate::enums::{ApiMethod, ContractRole, GateStatus, IssueUrgency, TicketStatus, VariableType};
use chrono::{DateTime, Utc};
use garde::Validate;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

fn validate_trimmed_non_empty(val: &str, _ctx: &()) -> garde::Result {
    if val.trim().is_empty() {
        return Err(garde::Error::new("This field is required"));
    }
    Ok(())
}

fn validate_invite_code(val: &str, _ctx: &()) -> garde::Result {
    let trimmed = val.trim();
    if trimmed.is_empty() {
        return Err(garde::Error::new("Invite code is required"));
    }
    if !(6..=12).contains(&trimmed.len()) || !trimmed.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(garde::Error::new("Enter a valid invite code"));
    }
    Ok(())
}

fn validate_password_match<'a>(password: &'a str) -> impl FnOnce(&str, &()) -> garde::Result + 'a {
    move |confirm, _| {
        if confirm != password {
            return Err(garde::Error::new("Passwords do not match"));
        }
        Ok(())
    }
}

fn validate_plan_order<'a>(
    plan_start: &'a DateTime<Utc>,
) -> impl FnOnce(&DateTime<Utc>, &()) -> garde::Result + 'a {
    move |plan_end, _| {
        if plan_start > plan_end {
            return Err(garde::Error::new("Start must be before End"));
        }
        Ok(())
    }
}

fn validate_opt_plan_order<'a>(
    plan_start: &'a Option<DateTime<Utc>>,
) -> impl FnOnce(&DateTime<Utc>, &()) -> garde::Result + 'a {
    move |plan_end, _| {
        if let Some(start) = plan_start
            && start > plan_end
        {
            return Err(garde::Error::new("Start must be before End"));
        }
        Ok(())
    }
}

fn validate_issue_type(val: &str, _ctx: &()) -> garde::Result {
    const ALLOWED: [&str; 6] = [
        "feature_request",
        "deadlinks",
        "missing_fields",
        "not_saving",
        "slow_loading",
        "other",
    ];
    if !ALLOWED.contains(&val) {
        return Err(garde::Error::new("Issue type is required"));
    }
    Ok(())
}

fn validate_specific_type<'a>(issue_type: &'a str) -> impl FnOnce(&str, &()) -> garde::Result + 'a {
    move |specific, _| {
        if issue_type == "other" && specific.trim().is_empty() {
            return Err(garde::Error::new("Specific type is required"));
        }
        Ok(())
    }
}

fn humanize_validation_message(path: &str, raw: &str) -> String {
    if raw.starts_with("not a valid email") {
        return "Enter a valid email address".to_string();
    }
    if raw == "length is lower than 1" {
        return "This field is required".to_string();
    }
    if let Some(min) = raw.strip_prefix("length is lower than ") {
        if path.contains("password") {
            return format!("Password must be at least {min} characters");
        }
        return format!("Must be at least {min} characters");
    }
    if let Some(max) = raw.strip_prefix("length is greater than ") {
        return format!("Must be {max} characters or fewer");
    }
    if raw.starts_with("not a valid url") {
        return "Enter a valid URL".to_string();
    }
    raw.to_string()
}

pub fn first_validation_error(report: &garde::Report) -> String {
    report
        .iter()
        .next()
        .map(|(path, err)| humanize_validation_message(&path.to_string(), err.message()))
        .unwrap_or_else(|| "Validation failed.".to_string())
}

pub fn field_validation_errors(report: &garde::Report) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for (path, err) in report.iter() {
        let key = path.to_string();
        let msg = humanize_validation_message(&key, err.message());
        map.entry(key).or_insert(msg);
    }
    map
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct LoginInput {
    #[garde(email)]
    pub email: String,
    #[garde(length(min = 1))]
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct StaffSignupInput {
    #[garde(custom(validate_trimmed_non_empty))]
    pub first_name: String,
    #[garde(custom(validate_trimmed_non_empty))]
    pub last_name: String,
    #[garde(email)]
    pub email: String,
    #[garde(custom(validate_trimmed_non_empty))]
    pub phone: String,
    #[garde(custom(validate_trimmed_non_empty))]
    pub job_title: String,
    #[garde(custom(validate_invite_code))]
    pub invite_code: String,
    #[garde(length(min = 6))]
    pub password: String,
    #[garde(length(min = 1), custom(validate_password_match(&self.password)))]
    pub confirm_password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct ClientSignupInput {
    #[garde(custom(validate_trimmed_non_empty))]
    pub first_name: String,
    #[garde(custom(validate_trimmed_non_empty))]
    pub last_name: String,
    #[garde(email)]
    pub email: String,
    #[garde(custom(validate_trimmed_non_empty))]
    pub phone: String,
    #[garde(custom(validate_invite_code))]
    pub invite_code: String,
    #[garde(length(min = 6))]
    pub password: String,
    #[garde(length(min = 1), custom(validate_password_match(&self.password)))]
    pub confirm_password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct ClientCreateInput {
    #[garde(custom(validate_trimmed_non_empty), length(max = 40))]
    pub client_name: String,
    #[garde(custom(validate_trimmed_non_empty), length(max = 20))]
    pub tin: String,
    #[garde(custom(validate_trimmed_non_empty), length(max = 120))]
    pub billing_address: String,
    #[garde(email)]
    pub email: String,
    #[garde(custom(validate_trimmed_non_empty), length(max = 32))]
    pub phone: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct ClientUpdateInput {
    #[garde(skip)]
    pub client_id: Uuid,
    #[garde(custom(validate_trimmed_non_empty), length(max = 40))]
    pub client_name: String,
    #[garde(custom(validate_trimmed_non_empty), length(max = 20))]
    pub tin: String,
    #[garde(custom(validate_trimmed_non_empty), length(max = 120))]
    pub billing_address: String,
    #[garde(email)]
    pub email: String,
    #[garde(custom(validate_trimmed_non_empty), length(max = 32))]
    pub phone: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct ProjectCreateInput {
    #[garde(custom(validate_trimmed_non_empty), length(max = 50))]
    pub name: String,
    #[garde(length(max = 160))]
    pub description: String,
    #[garde(skip)]
    pub client_id: Uuid,
    #[garde(skip)]
    pub plan_start: DateTime<Utc>,
    #[garde(custom(validate_plan_order(&self.plan_start)))]
    pub plan_end: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct ProjectUpdateInput {
    #[garde(skip)]
    pub project_id: Uuid,
    #[garde(custom(validate_trimmed_non_empty), length(max = 50))]
    pub name: String,
    #[garde(length(max = 160))]
    pub description: String,
    #[garde(skip)]
    pub client_id: Option<Uuid>,
    #[garde(skip)]
    pub plan_start: DateTime<Utc>,
    #[garde(custom(validate_plan_order(&self.plan_start)))]
    pub plan_end: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct StageCreateInput {
    #[garde(skip)]
    pub project_id: Uuid,
    #[garde(custom(validate_trimmed_non_empty), length(max = 20))]
    pub name: String,
    #[garde(length(max = 160))]
    pub description: String,
    #[garde(skip)]
    pub plan_start: DateTime<Utc>,
    #[garde(custom(validate_plan_order(&self.plan_start)))]
    pub plan_end: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct StageUpdateInput {
    #[garde(skip)]
    pub stage_id: Uuid,
    #[garde(custom(validate_trimmed_non_empty), length(max = 20))]
    pub name: String,
    #[garde(length(max = 160))]
    pub description: String,
    #[garde(skip)]
    pub plan_start: DateTime<Utc>,
    #[garde(custom(validate_plan_order(&self.plan_start)))]
    pub plan_end: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct PhaseCreateInput {
    #[garde(skip)]
    pub stage_id: Uuid,
    #[garde(custom(validate_trimmed_non_empty), length(max = 20))]
    pub name: String,
    #[garde(length(max = 60))]
    pub description: String,
    #[garde(skip)]
    pub plan_start: DateTime<Utc>,
    #[garde(custom(validate_plan_order(&self.plan_start)))]
    pub plan_end: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct PhaseUpdateInput {
    #[garde(skip)]
    pub phase_id: Uuid,
    #[garde(custom(validate_trimmed_non_empty), length(max = 20))]
    pub name: String,
    #[garde(length(max = 60))]
    pub description: String,
    #[garde(skip)]
    pub plan_start: DateTime<Utc>,
    #[garde(custom(validate_plan_order(&self.plan_start)))]
    pub plan_end: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct ModuleCreateInput {
    #[garde(skip)]
    pub phase_id: Uuid,
    #[garde(custom(validate_trimmed_non_empty), length(max = 35))]
    pub name: String,
    #[garde(skip)]
    pub plan_start: DateTime<Utc>,
    #[garde(custom(validate_plan_order(&self.plan_start)))]
    pub plan_end: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct ModuleUpdateInput {
    #[garde(skip)]
    pub module_id: Uuid,
    #[garde(custom(validate_trimmed_non_empty), length(max = 35))]
    pub name: String,
    #[garde(skip)]
    pub plan_start: DateTime<Utc>,
    #[garde(custom(validate_plan_order(&self.plan_start)))]
    pub plan_end: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct WorkflowCreateInput {
    #[garde(skip)]
    pub module_id: Uuid,
    #[garde(custom(validate_trimmed_non_empty), length(max = 35))]
    pub name: String,
    #[garde(skip)]
    pub plan_start: DateTime<Utc>,
    #[garde(custom(validate_plan_order(&self.plan_start)))]
    pub plan_end: DateTime<Utc>,
    #[garde(skip)]
    pub is_approved: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct WorkflowUpdateInput {
    #[garde(skip)]
    pub workflow_id: Uuid,
    #[garde(custom(validate_trimmed_non_empty), length(max = 35))]
    pub name: String,
    #[garde(skip)]
    pub plan_start: DateTime<Utc>,
    #[garde(custom(validate_plan_order(&self.plan_start)))]
    pub plan_end: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct TicketCreateInput {
    #[garde(skip)]
    pub workflow_id: Uuid,
    #[garde(custom(validate_trimmed_non_empty), length(max = 50))]
    pub name: String,
    #[garde(length(max = 360))]
    pub description: Option<String>,
    #[garde(skip)]
    pub assignee_ids: Vec<Uuid>,
    #[garde(skip)]
    pub watcher_id: Option<Uuid>,
    #[garde(skip)]
    pub tag_ids: Vec<Uuid>,
    #[garde(skip)]
    pub plan_start_at: Option<DateTime<Utc>>,
    #[garde(custom(validate_opt_plan_order(&self.plan_start_at)))]
    pub plan_end_at: DateTime<Utc>,
    #[garde(skip)]
    pub api_method: Option<ApiMethod>,
    #[garde(length(max = 255))]
    pub api_route: Option<String>,
    #[garde(skip)]
    pub issue_id: Option<Uuid>,
    #[garde(skip)]
    pub image_urls: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct TicketUpdateInput {
    #[garde(skip)]
    pub ticket_id: Uuid,
    #[garde(custom(validate_trimmed_non_empty), length(max = 50))]
    pub name: String,
    #[garde(length(max = 360))]
    pub description: Option<String>,
    #[garde(skip)]
    pub status: TicketStatus,
    #[garde(skip)]
    pub assignee_ids: Vec<Uuid>,
    #[garde(skip)]
    pub watcher_id: Option<Uuid>,
    #[garde(skip)]
    pub tag_ids: Vec<Uuid>,
    /// Explicitly supports clearing `plan_start_at` back to `None` (Bug Fix #5).
    #[garde(skip)]
    pub plan_start_at: Option<DateTime<Utc>>,
    #[garde(custom(validate_opt_plan_order(&self.plan_start_at)))]
    pub plan_end_at: DateTime<Utc>,
    #[garde(skip)]
    pub api_method: Option<ApiMethod>,
    #[garde(length(max = 255))]
    pub api_route: Option<String>,
    #[garde(skip)]
    pub issue_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct TagCreateInput {
    #[garde(custom(validate_trimmed_non_empty), length(max = 12))]
    pub name: String,
    #[garde(length(max = 40))]
    pub description: Option<String>,
    #[garde(skip)]
    pub color: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct TagUpdateInput {
    #[garde(skip)]
    pub tag_id: Uuid,
    #[garde(custom(validate_trimmed_non_empty), length(max = 12))]
    pub name: String,
    #[garde(length(max = 40))]
    pub description: Option<String>,
    #[garde(skip)]
    pub color: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct GateDecisionInput {
    #[garde(skip)]
    pub gate_id: Uuid,
    #[garde(skip)]
    pub decision: GateStatus,
    #[garde(length(max = 2000))]
    pub feedback: String,
    #[garde(skip)]
    pub image_urls: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct ContractApproveInput {
    #[garde(skip)]
    pub project_id: Uuid,
    #[garde(skip)]
    pub role: ContractRole,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct VariableCreateInput {
    #[garde(skip)]
    pub project_id: Uuid,
    #[garde(custom(validate_trimmed_non_empty), length(max = 20))]
    pub name: String,
    #[garde(skip)]
    pub var_type: VariableType,
    #[garde(custom(validate_trimmed_non_empty), length(max = 4096))]
    pub value: String,
    #[garde(length(max = 2000))]
    pub notes_team: String,
    #[garde(length(max = 2000))]
    pub notes_client: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct VariableUpdateInput {
    #[garde(skip)]
    pub variable_id: Uuid,
    #[garde(custom(validate_trimmed_non_empty), length(max = 20))]
    pub name: String,
    #[garde(skip)]
    pub var_type: VariableType,
    #[garde(custom(validate_trimmed_non_empty), length(max = 4096))]
    pub value: String,
    #[garde(length(max = 2000))]
    pub notes_team: String,
    #[garde(length(max = 2000))]
    pub notes_client: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct IssueStepInput {
    #[garde(length(max = 200))]
    pub description: String,
    #[garde(skip)]
    pub image: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct IssueCreateInput {
    #[garde(skip)]
    pub project_id: Uuid,
    #[garde(custom(validate_trimmed_non_empty), length(max = 60))]
    pub name: String,
    #[garde(custom(validate_issue_type))]
    pub issue_type: String,
    #[garde(length(max = 60), custom(validate_specific_type(&self.issue_type)))]
    pub specific_type: String,
    #[garde(skip)]
    pub urgency: IssueUrgency,
    #[garde(length(max = 300))]
    pub description: String,
    #[garde(length(max = 60))]
    pub system_env: String,
    #[garde(skip)]
    pub time_of_error: Option<DateTime<Utc>>,
    #[garde(length(max = 20), dive)]
    pub steps: Vec<IssueStepInput>,
}
