use super::sea_orm_active_enums::Action;
use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(schema_name = "public", table_name = "HistoryEvent")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub history_event_id: Uuid,
    pub action: Action,
    pub performed_at: DateTimeWithTimeZone,
    pub ticket_id: Uuid,
    pub target_profile_id: Option<Uuid>,
    pub performed_by: Uuid,
    pub details: Option<String>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {
    #[sea_orm(
        belongs_to = "super::profiles::Entity",
        from = "Column::PerformedBy",
        to = "super::profiles::Column::ProfileId"
    )]
    Performer,
    #[sea_orm(
        belongs_to = "super::profiles::Entity",
        from = "Column::TargetProfileId",
        to = "super::profiles::Column::ProfileId"
    )]
    TargetProfile,
    #[sea_orm(
        belongs_to = "super::tickets::Entity",
        from = "Column::TicketId",
        to = "super::tickets::Column::TicketId"
    )]
    Tickets,
}

impl Related<super::tickets::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Tickets.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
