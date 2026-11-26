use super::sea_orm_active_enums::CommentParentType;
use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(schema_name = "public", table_name = "Comments")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub comment_id: Uuid,
    pub creation_date: DateTimeWithTimeZone,
    pub profile_id: Uuid,
    pub description: String,
    pub parent_type: CommentParentType,
    pub parent_id: Uuid,
    pub is_deleted: bool,
    pub deleted_at: Option<DateTimeWithTimeZone>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {
    #[sea_orm(
        belongs_to = "super::profiles::Entity",
        from = "Column::ProfileId",
        to = "super::profiles::Column::ProfileId"
    )]
    Profiles,
    #[sea_orm(has_one = "super::gates::Entity")]
    Gates,
}

impl Related<super::profiles::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Profiles.def()
    }
}

impl Related<super::gates::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Gates.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
