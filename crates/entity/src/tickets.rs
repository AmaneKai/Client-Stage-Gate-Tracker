use super::sea_orm_active_enums::{ApiMethod, Status};
use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(schema_name = "public", table_name = "Tickets")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub ticket_id: Uuid,
    pub assignment_date: DateTimeWithTimeZone,
    pub actual_end_at: Option<DateTimeWithTimeZone>,
    pub plan_end_at: DateTimeWithTimeZone,
    pub name: String,
    pub description: Option<String>,
    pub status: Status,
    pub workflow_id: Uuid,
    pub is_deleted: bool,
    pub deleted_at: Option<DateTimeWithTimeZone>,
    pub watcher_id: Option<Uuid>,
    pub api_route: Option<String>,
    pub api_method: Option<ApiMethod>,
    pub plan_start_at: Option<DateTimeWithTimeZone>,
    pub actual_start_at: Option<DateTimeWithTimeZone>,
    pub parent_id: Option<Uuid>,
    #[sea_orm(unique)]
    pub issue_id: Option<Uuid>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {
    #[sea_orm(has_many = "super::history_event::Entity")]
    HistoryEvent,
    #[sea_orm(has_many = "super::ticket_assigned::Entity")]
    TicketAssigned,
    #[sea_orm(has_many = "super::ticket_tags::Entity")]
    TicketTags,
    #[sea_orm(
        belongs_to = "super::issues::Entity",
        from = "Column::IssueId",
        to = "super::issues::Column::IssueId"
    )]
    Issues,
    #[sea_orm(
        belongs_to = "Entity",
        from = "Column::ParentId",
        to = "Column::TicketId"
    )]
    Parent,
    #[sea_orm(
        belongs_to = "super::profiles::Entity",
        from = "Column::WatcherId",
        to = "super::profiles::Column::ProfileId"
    )]
    Profiles,
    #[sea_orm(
        belongs_to = "super::workflows::Entity",
        from = "Column::WorkflowId",
        to = "super::workflows::Column::WorkflowId"
    )]
    Workflows,
}

impl Related<super::history_event::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::HistoryEvent.def()
    }
}

impl Related<super::ticket_assigned::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::TicketAssigned.def()
    }
}

impl Related<super::ticket_tags::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::TicketTags.def()
    }
}

impl Related<super::issues::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Issues.def()
    }
}

impl Related<super::workflows::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Workflows.def()
    }
}

impl Related<super::profiles::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Profiles.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
