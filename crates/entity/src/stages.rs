use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(schema_name = "public", table_name = "Stages")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub stage_id: Uuid,
    pub number: Option<i32>,
    pub actual_end_at: Option<DateTimeWithTimeZone>,
    pub name: String,
    pub project_id: Uuid,
    pub is_deleted: bool,
    pub deleted_at: Option<DateTimeWithTimeZone>,
    pub description: Option<String>,
    pub plan_end_at: DateTimeWithTimeZone,
    pub plan_start_at: DateTimeWithTimeZone,
    pub actual_start_at: Option<DateTimeWithTimeZone>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {
    #[sea_orm(has_many = "super::gates::Entity")]
    Gates,
    #[sea_orm(has_many = "super::phases::Entity")]
    Phases,
    #[sea_orm(
        belongs_to = "super::projects::Entity",
        from = "Column::ProjectId",
        to = "super::projects::Column::ProjectId"
    )]
    Projects,
}

impl Related<super::gates::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Gates.def()
    }
}

impl Related<super::phases::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Phases.def()
    }
}

impl Related<super::projects::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Projects.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
