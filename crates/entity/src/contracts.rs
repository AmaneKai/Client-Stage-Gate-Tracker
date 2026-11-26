use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(schema_name = "public", table_name = "Contracts")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub contract_id: Uuid,
    #[sea_orm(unique)]
    pub project_id: Uuid,
    pub client_id: Uuid,
    #[sea_orm(unique)]
    pub file_path: Option<String>,
    pub client_signature: Option<String>,
    pub is_deleted: bool,
    pub deleted_at: Option<DateTimeWithTimeZone>,
    pub project_owner_signature: Option<String>,
    pub client_signed_at: Option<DateTimeWithTimeZone>,
    pub project_owner_signed_at: Option<DateTimeWithTimeZone>,
    #[sea_orm(unique)]
    pub contract_name: Option<String>,
    pub client_initials: Option<String>,
    pub project_owner_initials: Option<String>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {
    #[sea_orm(
        belongs_to = "super::clients::Entity",
        from = "Column::ClientId",
        to = "super::clients::Column::ClientId"
    )]
    Clients,
    #[sea_orm(
        belongs_to = "super::projects::Entity",
        from = "Column::ProjectId",
        to = "super::projects::Column::ProjectId"
    )]
    Projects,
}

impl Related<super::clients::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Clients.def()
    }
}

impl Related<super::projects::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Projects.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
