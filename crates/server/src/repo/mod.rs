pub mod auth_profile;
pub mod clients;
pub mod contracts;
pub mod dashboard;
pub mod gates;
pub mod issues;
pub mod projects;
pub mod stages;
pub mod tickets;
pub mod variables;

use chrono::{DateTime, FixedOffset, Utc};
use domain::{
    ApiMethod, CommentParentType, GateStatus, HistoryAction, ImageParentType, IssueStatus,
    IssueUrgency, ProjectStatus, TicketStatus, VariableType,
};
use sea_orm::DbErr;

pub fn to_fixed(dt: DateTime<Utc>) -> DateTime<FixedOffset> {
    dt.fixed_offset()
}

pub fn to_utc(dt: DateTime<FixedOffset>) -> DateTime<Utc> {
    dt.with_timezone(&Utc)
}

pub fn is_unique_violation(err: &DbErr) -> bool {
    let msg = err.to_string();
    msg.contains("23505") || msg.contains("duplicate key value violates unique constraint")
}

pub fn entity_to_project_status(s: &entity::ProjectStatus) -> ProjectStatus {
    match s {
        entity::ProjectStatus::Active => ProjectStatus::Active,
        entity::ProjectStatus::Pending => ProjectStatus::Pending,
        entity::ProjectStatus::Completed => ProjectStatus::Completed,
    }
}

pub fn domain_to_project_status(s: ProjectStatus) -> entity::ProjectStatus {
    match s {
        ProjectStatus::Active => entity::ProjectStatus::Active,
        ProjectStatus::Pending => entity::ProjectStatus::Pending,
        ProjectStatus::Completed => entity::ProjectStatus::Completed,
    }
}

pub fn entity_to_ticket_status(s: &entity::Status) -> TicketStatus {
    match s {
        entity::Status::Pending => TicketStatus::Pending,
        entity::Status::InProgress => TicketStatus::InProgress,
        entity::Status::Finished => TicketStatus::Finished,
    }
}

pub fn domain_to_ticket_status(s: TicketStatus) -> entity::Status {
    match s {
        TicketStatus::Pending => entity::Status::Pending,
        TicketStatus::InProgress => entity::Status::InProgress,
        TicketStatus::Finished => entity::Status::Finished,
    }
}

pub fn entity_to_gate_status(s: &entity::GateStatus) -> GateStatus {
    match s {
        entity::GateStatus::Pending => GateStatus::Pending,
        entity::GateStatus::Approved => GateStatus::Approved,
        entity::GateStatus::Rejected => GateStatus::Rejected,
    }
}

pub fn domain_to_gate_status(s: GateStatus) -> entity::GateStatus {
    match s {
        GateStatus::Pending => entity::GateStatus::Pending,
        GateStatus::Approved => entity::GateStatus::Approved,
        GateStatus::Rejected => entity::GateStatus::Rejected,
    }
}

pub fn entity_to_issue_urgency(s: &entity::IssueUrgency) -> IssueUrgency {
    match s {
        entity::IssueUrgency::Low => IssueUrgency::Low,
        entity::IssueUrgency::Medium => IssueUrgency::Medium,
        entity::IssueUrgency::High => IssueUrgency::High,
    }
}

pub fn domain_to_issue_urgency(s: IssueUrgency) -> entity::IssueUrgency {
    match s {
        IssueUrgency::Low => entity::IssueUrgency::Low,
        IssueUrgency::Medium => entity::IssueUrgency::Medium,
        IssueUrgency::High => entity::IssueUrgency::High,
    }
}

pub fn entity_to_issue_status(s: &entity::IssueStatus) -> IssueStatus {
    match s {
        entity::IssueStatus::Unlinked => IssueStatus::Unlinked,
        entity::IssueStatus::Linked => IssueStatus::Linked,
        entity::IssueStatus::Resolved => IssueStatus::Resolved,
    }
}

pub fn domain_to_issue_status(s: IssueStatus) -> entity::IssueStatus {
    match s {
        IssueStatus::Unlinked => entity::IssueStatus::Unlinked,
        IssueStatus::Linked => entity::IssueStatus::Linked,
        IssueStatus::Resolved => entity::IssueStatus::Resolved,
    }
}

pub fn entity_to_variable_type(s: &entity::VariableType) -> VariableType {
    match s {
        entity::VariableType::Link => VariableType::Link,
        entity::VariableType::Credential => VariableType::Credential,
        entity::VariableType::Repository => VariableType::Repository,
    }
}

pub fn domain_to_variable_type(s: VariableType) -> entity::VariableType {
    match s {
        VariableType::Link => entity::VariableType::Link,
        VariableType::Credential => entity::VariableType::Credential,
        VariableType::Repository => entity::VariableType::Repository,
    }
}

pub fn entity_to_api_method(s: &entity::ApiMethod) -> ApiMethod {
    match s {
        entity::ApiMethod::Get => ApiMethod::Get,
        entity::ApiMethod::Post => ApiMethod::Post,
        entity::ApiMethod::Put => ApiMethod::Put,
        entity::ApiMethod::Delete => ApiMethod::Delete,
    }
}

pub fn domain_to_api_method(s: ApiMethod) -> entity::ApiMethod {
    match s {
        ApiMethod::Get => entity::ApiMethod::Get,
        ApiMethod::Post => entity::ApiMethod::Post,
        ApiMethod::Put => entity::ApiMethod::Put,
        ApiMethod::Delete => entity::ApiMethod::Delete,
    }
}

pub fn entity_to_history_action(s: &entity::Action) -> HistoryAction {
    match s {
        entity::Action::Created => HistoryAction::Created,
        entity::Action::Finished => HistoryAction::Finished,
        entity::Action::UpdatedStatus => HistoryAction::UpdatedStatus,
        entity::Action::Renamed => HistoryAction::Renamed,
        entity::Action::CommentAdded => HistoryAction::CommentAdded,
        entity::Action::Assigned => HistoryAction::Assigned,
        entity::Action::Unassigned => HistoryAction::Unassigned,
        entity::Action::Delete => HistoryAction::Delete,
        entity::Action::WatcherChanged => HistoryAction::WatcherChanged,
    }
}

pub fn domain_to_history_action(s: HistoryAction) -> entity::Action {
    match s {
        HistoryAction::Created => entity::Action::Created,
        HistoryAction::Finished => entity::Action::Finished,
        HistoryAction::UpdatedStatus => entity::Action::UpdatedStatus,
        HistoryAction::Renamed => entity::Action::Renamed,
        HistoryAction::CommentAdded => entity::Action::CommentAdded,
        HistoryAction::Assigned => entity::Action::Assigned,
        HistoryAction::Unassigned => entity::Action::Unassigned,
        HistoryAction::Delete => entity::Action::Delete,
        HistoryAction::WatcherChanged => entity::Action::WatcherChanged,
    }
}

pub fn domain_to_comment_parent(s: CommentParentType) -> entity::CommentParentType {
    match s {
        CommentParentType::TicketComment => entity::CommentParentType::TicketComment,
        CommentParentType::GateComment => entity::CommentParentType::GateComment,
    }
}

pub fn domain_to_image_parent(s: ImageParentType) -> entity::ImageParentType {
    match s {
        ImageParentType::Ticket => entity::ImageParentType::Ticket,
        ImageParentType::TicketComment => entity::ImageParentType::TicketComment,
        ImageParentType::GateComment => entity::ImageParentType::GateComment,
        ImageParentType::Profile => entity::ImageParentType::Profile,
        ImageParentType::IssueStep => entity::ImageParentType::IssueStep,
    }
}
