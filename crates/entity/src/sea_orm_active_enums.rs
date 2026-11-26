use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, Deserialize)]
#[sea_orm(rs_type = "String", db_type = "Enum", enum_name = "VariableType")]
pub enum VariableType {
    #[sea_orm(string_value = "LINK")]
    Link,
    #[sea_orm(string_value = "CREDENTIAL")]
    Credential,
    #[sea_orm(string_value = "REPOSITORY")]
    Repository,
}

#[derive(Debug, Clone, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, Deserialize)]
#[sea_orm(rs_type = "String", db_type = "Enum", enum_name = "action")]
pub enum Action {
    #[sea_orm(string_value = "CREATED")]
    Created,
    #[sea_orm(string_value = "FINISHED")]
    Finished,
    #[sea_orm(string_value = "UPDATED_STATUS")]
    UpdatedStatus,
    #[sea_orm(string_value = "RENAMED")]
    Renamed,
    #[sea_orm(string_value = "COMMENT_ADDED")]
    CommentAdded,
    #[sea_orm(string_value = "ASSIGNED")]
    Assigned,
    #[sea_orm(string_value = "UNASSIGNED")]
    Unassigned,
    #[sea_orm(string_value = "DELETE")]
    Delete,
    #[sea_orm(string_value = "WATCHER_CHANGED")]
    WatcherChanged,
}

#[derive(Debug, Clone, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, Deserialize)]
#[sea_orm(rs_type = "String", db_type = "Enum", enum_name = "status")]
pub enum Status {
    #[sea_orm(string_value = "PENDING")]
    Pending,
    #[sea_orm(string_value = "IN_PROGRESS")]
    InProgress,
    #[sea_orm(string_value = "FINISHED")]
    Finished,
}

#[derive(Debug, Clone, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, Deserialize)]
#[sea_orm(rs_type = "String", db_type = "Enum", enum_name = "CommentParentType")]
pub enum CommentParentType {
    #[sea_orm(string_value = "TICKET_COMMENT")]
    TicketComment,
    #[sea_orm(string_value = "GATE_COMMENT")]
    GateComment,
}

#[derive(Debug, Clone, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, Deserialize)]
#[sea_orm(rs_type = "String", db_type = "Enum", enum_name = "ImageParentType")]
pub enum ImageParentType {
    #[sea_orm(string_value = "TICKET")]
    Ticket,
    #[sea_orm(string_value = "TICKET_COMMENT")]
    TicketComment,
    #[sea_orm(string_value = "GATE_COMMENT")]
    GateComment,
    #[sea_orm(string_value = "PROFILE")]
    Profile,
    #[sea_orm(string_value = "ISSUE_STEP")]
    IssueStep,
}

#[derive(Debug, Clone, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, Deserialize)]
#[sea_orm(rs_type = "String", db_type = "Enum", enum_name = "ApiMethod")]
pub enum ApiMethod {
    #[sea_orm(string_value = "GET")]
    Get,
    #[sea_orm(string_value = "POST")]
    Post,
    #[sea_orm(string_value = "PUT")]
    Put,
    #[sea_orm(string_value = "DELETE")]
    Delete,
}

#[derive(Debug, Clone, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, Deserialize)]
#[sea_orm(rs_type = "String", db_type = "Enum", enum_name = "ProjectStatus")]
pub enum ProjectStatus {
    #[sea_orm(string_value = "ACTIVE")]
    Active,
    #[sea_orm(string_value = "PENDING")]
    Pending,
    #[sea_orm(string_value = "COMPLETED")]
    Completed,
}

#[derive(Debug, Clone, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, Deserialize)]
#[sea_orm(rs_type = "String", db_type = "Enum", enum_name = "GateStatus")]
pub enum GateStatus {
    #[sea_orm(string_value = "PENDING")]
    Pending,
    #[sea_orm(string_value = "APPROVED")]
    Approved,
    #[sea_orm(string_value = "REJECTED")]
    Rejected,
}

#[derive(Debug, Clone, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, Deserialize)]
#[sea_orm(rs_type = "String", db_type = "Enum", enum_name = "IssueUrgency")]
pub enum IssueUrgency {
    #[sea_orm(string_value = "LOW")]
    Low,
    #[sea_orm(string_value = "MEDIUM")]
    Medium,
    #[sea_orm(string_value = "HIGH")]
    High,
}

#[derive(Debug, Clone, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, Deserialize)]
#[sea_orm(rs_type = "String", db_type = "Enum", enum_name = "IssueStatus")]
pub enum IssueStatus {
    #[sea_orm(string_value = "UNLINKED")]
    Unlinked,
    #[sea_orm(string_value = "LINKED")]
    Linked,
    #[sea_orm(string_value = "RESOLVED")]
    Resolved,
}
