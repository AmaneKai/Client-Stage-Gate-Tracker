use crate::enums::{
    ApiMethod, ContractRole, DashboardRole, GateStatus, HistoryAction, IssueStatus, IssueUrgency,
    ProjectStatus, TicketStatus, VariableType,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileDto {
    pub profile_id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub phone: Option<String>,
    pub job_title: Option<String>,
    pub client_id: Option<Uuid>,
    pub client_name: Option<String>,
    pub department_id: Option<Uuid>,
    pub department_name: Option<String>,
}

impl ProfileDto {
    pub fn full_name(&self) -> String {
        format!("{} {}", self.first_name, self.last_name)
            .trim()
            .to_string()
    }

    pub fn is_client(&self) -> bool {
        self.client_id.is_some()
    }

    pub fn is_department_owner(&self) -> bool {
        !self.is_client() && self.department_name.as_deref() == Some("Project Owner")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamMemberDto {
    pub profile_id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub phone: Option<String>,
    pub job_title: Option<String>,
    pub department_id: Option<Uuid>,
    pub department_name: Option<String>,
}

impl TeamMemberDto {
    pub fn full_name(&self) -> String {
        format!("{} {}", self.first_name, self.last_name)
            .trim()
            .to_string()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientTeamMemberDto {
    pub profile_id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub phone: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientSummaryDto {
    pub client_id: Uuid,
    pub client_name: String,
    pub tin: String,
    pub billing_address: String,
    pub email: String,
    pub phone: String,
    pub has_invite_code: bool,
    pub members: Vec<ClientTeamMemberDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientInviteResultDto {
    pub client: ClientSummaryDto,
    pub invite_code: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StaffInviteResultDto {
    pub department: String,
    pub invite_code: String,
}

// ── Dashboard DTOs ────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DashboardAssigneeDto {
    pub profile_id: Uuid,
    pub full_name: String,
    pub initials: String,
    pub color: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DashboardTicketDto {
    pub ticket_id: Uuid,
    pub name: String,
    pub project_id: Uuid,
    pub project_name: String,
    pub workflow_id: Uuid,
    pub status: TicketStatus,
    pub tag_name: Option<String>,
    pub tag_color: Option<String>,
    pub assignees: Vec<DashboardAssigneeDto>,
    pub plan_end_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeeklyVelocityDto {
    pub value: usize,
    pub change: String,
    pub change_positive: bool,
    pub daily: [usize; 7],
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpcomingDeadlinesDto {
    pub today_count: usize,
    pub this_week_count: usize,
    pub this_month_count: usize,
    pub urgency_label: String,
    pub is_urgent: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivitySparklinesDto {
    pub weekly_velocity: WeeklyVelocityDto,
    pub risk_factor: String,
    pub upcoming_deadlines: UpcomingDeadlinesDto,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IssueStatsDto {
    pub high: usize,
    pub medium: usize,
    pub low: usize,
    pub assigned: usize,
    pub unassigned: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingContractDto {
    pub contract_id: Uuid,
    pub project_id: Uuid,
    pub project_name: String,
    pub document_name: String,
    pub is_executed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DashboardDataDto {
    pub role: DashboardRole,
    pub my_tickets: Vec<DashboardTicketDto>,
    pub watched_tickets: Vec<DashboardTicketDto>,
    pub sparklines: Option<ActivitySparklinesDto>,
    pub issue_stats: Option<IssueStatsDto>,
    pub contracts: Vec<PendingContractDto>,
}

// ── Projects & Members DTOs ───────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectCardDto {
    pub project_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub status: ProjectStatus,
    pub client_id: Option<Uuid>,
    pub client_name: Option<String>,
    pub plan_start_at: DateTime<Utc>,
    pub plan_end_at: DateTime<Utc>,
    pub actual_start_at: Option<DateTime<Utc>>,
    pub actual_end_at: Option<DateTime<Utc>>,
    pub is_owner: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectMemberDto {
    pub user_id: Uuid,
    pub role_id: Uuid,
    pub role_name: String,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub department_name: Option<String>,
    pub is_client: bool,
}

impl ProjectMemberDto {
    pub fn full_name(&self) -> String {
        format!("{} {}", self.first_name, self.last_name)
            .trim()
            .to_string()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExpiringTicketDto {
    pub ticket_id: Uuid,
    pub name: String,
    pub workflow_id: Uuid,
    pub plan_end_at: DateTime<Utc>,
    pub days_left: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CountProgressDto {
    pub done: usize,
    pub total: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectStatsDto {
    pub phases: CountProgressDto,
    pub modules: CountProgressDto,
    pub workflows: CountProgressDto,
    pub tickets: CountProgressDto,
    pub expiring_tickets: Vec<ExpiringTicketDto>,
}

// ── Stages, Phases, Modules, Workflows DTOs ───────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageSummaryDto {
    pub stage_id: Uuid,
    pub project_id: Uuid,
    pub number: Option<i32>,
    pub name: String,
    pub description: Option<String>,
    pub plan_start_at: DateTime<Utc>,
    pub plan_end_at: DateTime<Utc>,
    pub actual_start_at: Option<DateTime<Utc>>,
    pub actual_end_at: Option<DateTime<Utc>>,
    pub approved: bool,
    pub phases: CountProgressDto,
    pub modules: CountProgressDto,
    pub workflows: CountProgressDto,
    pub tickets: CountProgressDto,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectStructureDto {
    pub project: ProjectCardDto,
    pub stages: Vec<StageSummaryDto>,
    pub stats: ProjectStatsDto,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowNodeDto {
    pub workflow_id: Uuid,
    pub module_id: Uuid,
    pub number: usize,
    pub name: String,
    pub sort_key: Option<String>,
    pub is_approved: bool,
    pub plan_start_at: DateTime<Utc>,
    pub plan_end_at: DateTime<Utc>,
    pub actual_start_at: Option<DateTime<Utc>>,
    pub actual_end_at: Option<DateTime<Utc>>,
    pub ticket_count: usize,
    pub progress: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleNodeDto {
    pub module_id: Uuid,
    pub phase_id: Uuid,
    pub name: String,
    pub plan_start_at: DateTime<Utc>,
    pub plan_end_at: DateTime<Utc>,
    pub actual_start_at: Option<DateTime<Utc>>,
    pub actual_end_at: Option<DateTime<Utc>>,
    pub workflows: Vec<WorkflowNodeDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhaseNodeDto {
    pub phase_id: Uuid,
    pub stage_id: Uuid,
    pub number: usize,
    pub name: String,
    pub description: Option<String>,
    pub sort_key: Option<String>,
    pub plan_start_at: DateTime<Utc>,
    pub plan_end_at: DateTime<Utc>,
    pub actual_start_at: Option<DateTime<Utc>>,
    pub actual_end_at: Option<DateTime<Utc>>,
    pub modules: Vec<ModuleNodeDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageTreeDto {
    pub stage_id: Uuid,
    pub project_id: Uuid,
    pub project_name: String,
    pub number: Option<i32>,
    pub name: String,
    pub description: Option<String>,
    pub plan_start_at: DateTime<Utc>,
    pub plan_end_at: DateTime<Utc>,
    pub actual_start_at: Option<DateTime<Utc>>,
    pub actual_end_at: Option<DateTime<Utc>>,
    pub phases: Vec<PhaseNodeDto>,
}

// ── Tickets, Tags, Comments & History DTOs ────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TagDto {
    pub tag_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub color: Option<String>,
    pub is_protected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TicketAssigneeDto {
    pub profile_id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
}

impl TicketAssigneeDto {
    pub fn full_name(&self) -> String {
        format!("{} {}", self.first_name, self.last_name)
            .trim()
            .to_string()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TicketDto {
    pub ticket_id: Uuid,
    pub workflow_id: Uuid,
    pub parent_id: Option<Uuid>,
    pub name: String,
    pub description: Option<String>,
    pub status: TicketStatus,
    pub plan_start_at: Option<DateTime<Utc>>,
    pub plan_end_at: DateTime<Utc>,
    pub actual_start_at: Option<DateTime<Utc>>,
    pub actual_end_at: Option<DateTime<Utc>>,
    pub watcher_id: Option<Uuid>,
    pub watcher_name: Option<String>,
    pub api_method: Option<ApiMethod>,
    pub api_route: Option<String>,
    pub issue_id: Option<Uuid>,
    pub assignees: Vec<TicketAssigneeDto>,
    pub tags: Vec<TagDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowContextDto {
    pub workflow_id: Uuid,
    pub workflow_name: String,
    pub module_id: Uuid,
    pub module_name: String,
    pub phase_id: Uuid,
    pub phase_number: usize,
    pub phase_name: String,
    pub stage_id: Uuid,
    pub stage_name: String,
    pub project_id: Uuid,
    pub project_name: String,
    pub tickets: Vec<TicketDto>,
    pub project_members: Vec<TicketAssigneeDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageDto {
    pub image_id: Uuid,
    pub image_src: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommentDto {
    pub comment_id: Uuid,
    pub creation_date: DateTime<Utc>,
    pub profile_id: Uuid,
    pub author_name: String,
    pub description: String,
    pub images: Vec<ImageDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEventDto {
    pub history_event_id: Uuid,
    pub action: HistoryAction,
    pub performed_at: DateTime<Utc>,
    pub performed_by: Uuid,
    pub performer_name: String,
    pub target_profile_id: Option<Uuid>,
    pub target_name: Option<String>,
    pub details: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TicketActivityDto {
    pub images: Vec<ImageDto>,
    pub comments: Vec<CommentDto>,
    pub history: Vec<HistoryEventDto>,
}

// ── Gates DTOs ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateItemDto {
    pub gate_id: Uuid,
    pub number: Option<i32>,
    pub stage_id: Uuid,
    pub status: GateStatus,
    pub feedback_comment_id: Option<Uuid>,
    pub feedback_text: Option<String>,
    pub feedback_date: Option<DateTime<Utc>>,
    pub reviewer_name: Option<String>,
    pub feedback_images: Vec<ImageDto>,
    pub discussion_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateOverviewDto {
    pub tree: StageTreeDto,
    pub gates: Vec<GateItemDto>,
    pub can_decide: bool,
    pub phases_finished: bool,
}

// ── Contract DTOs ─────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignatoryDto {
    pub role: ContractRole,
    pub role_label: String,
    pub party_name: String,
    pub signed_name: Option<String>,
    pub initials: Option<String>,
    pub signed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractDetailDto {
    pub contract_id: Uuid,
    pub project_id: Uuid,
    pub project_name: String,
    pub client_id: Uuid,
    pub client_name: String,
    pub contract_name: Option<String>,
    pub file_path: Option<String>,
    pub pdf_url: Option<String>,
    pub viewer_role: Option<ContractRole>,
    pub is_owner: bool,
    pub owner_signatory: SignatoryDto,
    pub client_signatory: SignatoryDto,
    pub executed_at: Option<DateTime<Utc>>,
}

// ── Variables DTOs ────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VariableDto {
    pub variable_id: Uuid,
    pub project_id: Uuid,
    pub name: String,
    pub var_type: VariableType,
    pub value: String,
    pub client_visible: bool,
    /// Always `None` over the wire for client viewers.
    pub notes_team: Option<String>,
    pub notes_client: String,
    pub created_at: DateTime<Utc>,
}

// ── Issues DTOs ───────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IssueStepDto {
    pub number: i32,
    pub step: String,
    pub image: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IssueDto {
    pub issue_id: Uuid,
    pub project_id: Uuid,
    pub name: String,
    pub issue_type: String,
    pub description: Option<String>,
    pub urgency: IssueUrgency,
    pub system_environment: Option<String>,
    pub time_of_error: Option<DateTime<Utc>>,
    pub reported_by: Option<Uuid>,
    pub reporter_name: String,
    pub reported_at: DateTime<Utc>,
    pub status: IssueStatus,
    pub linked_ticket_id: Option<Uuid>,
    pub linked_ticket_name: Option<String>,
    pub steps: Vec<IssueStepDto>,
}

// ── Gantt DTOs ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GanttRowDto {
    pub id: Uuid,
    pub name: String,
    pub number: Option<usize>,
    pub plan_start_at: DateTime<Utc>,
    pub plan_end_at: DateTime<Utc>,
    pub actual_start_at: Option<DateTime<Utc>>,
    pub actual_end_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectGanttDto {
    pub project_id: Uuid,
    pub project_name: String,
    pub phases: Vec<GanttRowDto>,
    pub modules: Vec<GanttRowDto>,
    pub workflows: Vec<GanttRowDto>,
}
