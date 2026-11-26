use super::sea_orm_active_enums::VariableType;
use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(schema_name = "public", table_name = "Variables")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub variable_id: Uuid,
    pub project_id: Uuid,
    pub name: String,
    pub r#type: VariableType,
    pub value: String,
    pub client_visible: bool,
    pub notes_team: String,
    pub notes_client: String,
    pub created_at: DateTimeWithTimeZone,
    pub is_deleted: bool,
    pub deleted_at: Option<DateTimeWithTimeZone>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {
    #[sea_orm(
        belongs_to = "super::projects::Entity",
        from = "Column::ProjectId",
        to = "super::projects::Column::ProjectId"
    )]
    Projects,
}

impl Related<super::projects::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Projects.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
