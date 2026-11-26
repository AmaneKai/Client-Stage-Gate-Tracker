use super::sea_orm_active_enums::{IssueStatus, IssueUrgency};
use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(schema_name = "public", table_name = "Issues")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub issue_id: Uuid,
    pub name: String,
    pub r#type: String,
    pub description: Option<String>,
    pub urgency: IssueUrgency,
    pub system_environment: Option<String>,
    pub time_of_error: Option<DateTimeWithTimeZone>,
    pub project_id: Uuid,
    pub reported_by: Option<Uuid>,
    pub reported_at: DateTimeWithTimeZone,
    pub status: IssueStatus,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {
    #[sea_orm(has_many = "super::issue_steps::Entity")]
    IssueSteps,
    #[sea_orm(
        belongs_to = "super::projects::Entity",
        from = "Column::ProjectId",
        to = "super::projects::Column::ProjectId"
    )]
    Projects,
    #[sea_orm(
        belongs_to = "super::profiles::Entity",
        from = "Column::ReportedBy",
        to = "super::profiles::Column::ProfileId"
    )]
    Profiles,
    #[sea_orm(has_many = "super::tickets::Entity")]
    Tickets,
}

impl Related<super::issue_steps::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::IssueSteps.def()
    }
}

impl Related<super::projects::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Projects.def()
    }
}

impl Related<super::profiles::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Profiles.def()
    }
}

impl Related<super::tickets::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Tickets.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
