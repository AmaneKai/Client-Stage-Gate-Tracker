use crate::authz;
use crate::repo::{
    domain_to_gate_status, entity_to_gate_status, stages::get_stage_tree, to_fixed, to_utc,
};
use chrono::Utc;
use domain::{
    AppError, AppResult, CommentDto, GateDecisionInput, GateItemDto, GateOverviewDto, GateStatus,
    ImageDto, all_phases_finished, derive_next_gate_number, gate_approval_dates,
};
use entity::{comments, gates, images, profiles, projects, stages};
use sea_orm::sea_query::Expr;
use sea_orm::{
    ActiveModelTrait, ActiveValue, ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter,
    QueryOrder, TransactionTrait,
};
use std::collections::HashMap;
use uuid::Uuid;

pub async fn get_gate_overview(
    db: &DatabaseConnection,
    user_id: Uuid,
    stage_id: Uuid,
) -> AppResult<GateOverviewDto> {
    let project_id = authz::resolve_stage_project(db, stage_id).await?;
    authz::assert_project_access(db, project_id, user_id).await?;

    let tree = get_stage_tree(db, user_id, stage_id).await?;
    let phase_ends: Vec<Option<chrono::DateTime<Utc>>> =
        tree.phases.iter().map(|p| p.actual_end_at).collect();
    let phases_finished = all_phases_finished(&phase_ends);

    let can_decide = authz::assert_project_client(
        db,
        project_id,
        user_id,
        "Only the project's client can approve or decline stage gates.",
    )
    .await
    .is_ok();

    let mut gate_rows = gates::Entity::find()
        .filter(gates::Column::StageId.eq(stage_id))
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    // Newest gates first (number desc, nulls last)
    gate_rows.sort_by(|a, b| match (b.number, a.number) {
        (Some(bn), Some(an)) => bn.cmp(&an),
        (Some(_), None) => std::cmp::Ordering::Greater,
        (None, Some(_)) => std::cmp::Ordering::Less,
        (None, None) => std::cmp::Ordering::Equal,
    });

    let gate_ids: Vec<Uuid> = gate_rows.iter().map(|g| g.gate_id).collect();
    let all_gate_comments = if gate_ids.is_empty() {
        vec![]
    } else {
        comments::Entity::find()
            .filter(comments::Column::ParentType.eq(entity::CommentParentType::GateComment))
            .filter(comments::Column::ParentId.is_in(gate_ids))
            .filter(comments::Column::IsDeleted.eq(false))
            .all(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    };

    let feedback_ids: Vec<Uuid> = gate_rows.iter().filter_map(|g| g.comment_id).collect();
    let feedback_images = if feedback_ids.is_empty() {
        vec![]
    } else {
        images::Entity::find()
            .filter(images::Column::ParentType.eq(entity::ImageParentType::GateComment))
            .filter(images::Column::ParentId.is_in(feedback_ids))
            .filter(images::Column::IsDeleted.eq(false))
            .all(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    };

    let mut imgs_by_comment: HashMap<Uuid, Vec<ImageDto>> = HashMap::new();
    for img in feedback_images {
        imgs_by_comment
            .entry(img.parent_id)
            .or_default()
            .push(ImageDto {
                image_id: img.image_id,
                image_src: img.image_src,
            });
    }

    let comment_by_id: HashMap<Uuid, &comments::Model> = all_gate_comments
        .iter()
        .map(|c| (c.comment_id, c))
        .collect();

    let mut pids: Vec<Uuid> = all_gate_comments.iter().map(|c| c.profile_id).collect();
    pids.sort();
    pids.dedup();
    let profs = if pids.is_empty() {
        vec![]
    } else {
        profiles::Entity::find()
            .filter(profiles::Column::ProfileId.is_in(pids))
            .all(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    };
    let name_map: HashMap<Uuid, String> = profs
        .into_iter()
        .map(|p| {
            (
                p.profile_id,
                format!("{} {}", p.first_name, p.last_name)
                    .trim()
                    .to_string(),
            )
        })
        .collect();

    let gates_dto: Vec<GateItemDto> = gate_rows
        .into_iter()
        .map(|g| {
            let fb = g
                .comment_id
                .and_then(|cid| comment_by_id.get(&cid).copied());
            let discussion_count = all_gate_comments
                .iter()
                .filter(|c| c.parent_id == g.gate_id && Some(c.comment_id) != g.comment_id)
                .count();
            GateItemDto {
                gate_id: g.gate_id,
                number: g.number,
                stage_id: g.stage_id,
                status: entity_to_gate_status(&g.status),
                feedback_comment_id: g.comment_id,
                feedback_text: fb.map(|c| c.description.clone()),
                feedback_date: fb.map(|c| to_utc(c.creation_date)),
                reviewer_name: fb.and_then(|c| name_map.get(&c.profile_id).cloned()),
                feedback_images: g
                    .comment_id
                    .and_then(|cid| imgs_by_comment.remove(&cid))
                    .unwrap_or_default(),
                discussion_count,
            }
        })
        .collect();

    Ok(GateOverviewDto {
        tree,
        gates: gates_dto,
        can_decide,
        phases_finished,
    })
}

pub async fn decide_gate(
    db: &DatabaseConnection,
    supabase_url: &str,
    user_id: Uuid,
    input: GateDecisionInput,
) -> AppResult<()> {
    if !matches!(input.decision, GateStatus::Approved | GateStatus::Rejected) {
        return Err(AppError::Validation(
            "Decision must be APPROVED or REJECTED.".into(),
        ));
    }
    crate::crypto::validate_storage_image_urls(&input.image_urls, supabase_url)?;

    let project_id = authz::resolve_gate_project(db, input.gate_id).await?;
    authz::assert_project_client(
        db,
        project_id,
        user_id,
        "Only the project's client can approve or decline stage gates.",
    )
    .await?;

    let gate = gates::Entity::find_by_id(input.gate_id)
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Gate not found.".into()))?;

    if gate.status != entity::GateStatus::Pending {
        return Err(AppError::Conflict(
            "This gate has already been decided.".into(),
        ));
    }

    let tree = get_stage_tree(db, user_id, gate.stage_id).await?;
    let phase_ends: Vec<Option<chrono::DateTime<Utc>>> =
        tree.phases.iter().map(|p| p.actual_end_at).collect();
    if !all_phases_finished(&phase_ends) {
        return Err(AppError::BadRequest(
            "All phases under this stage must be finished before deciding the gate.".into(),
        ));
    }

    let txn = db
        .begin()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let stage = stages::Entity::find_by_id(gate.stage_id)
        .filter(stages::Column::IsDeleted.eq(false))
        .one(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Stage not found.".into()))?;

    let feedback_text = if input.feedback.trim().is_empty() {
        "No feedback provided.".to_string()
    } else {
        input.feedback.trim().to_string()
    };

    let comment = comments::ActiveModel {
        comment_id: ActiveValue::NotSet,
        creation_date: ActiveValue::NotSet,
        profile_id: ActiveValue::Set(user_id),
        description: ActiveValue::Set(feedback_text),
        parent_type: ActiveValue::Set(entity::CommentParentType::GateComment),
        parent_id: ActiveValue::Set(gate.gate_id),
        is_deleted: ActiveValue::Set(false),
        deleted_at: ActiveValue::Set(None),
    }
    .insert(&txn)
    .await
    .map_err(|e| AppError::Internal(e.to_string()))?;

    for url in input.image_urls {
        images::ActiveModel {
            image_id: ActiveValue::NotSet,
            image_src: ActiveValue::Set(url),
            parent_type: ActiveValue::Set(entity::ImageParentType::GateComment),
            parent_id: ActiveValue::Set(comment.comment_id),
            is_deleted: ActiveValue::Set(false),
            deleted_at: ActiveValue::Set(None),
        }
        .insert(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    }

    // Compare-and-set PENDING -> APPROVED/REJECTED
    let updated = gates::Entity::update_many()
        .col_expr(
            gates::Column::Status,
            Expr::value(domain_to_gate_status(input.decision)),
        )
        .col_expr(
            gates::Column::CommentId,
            Expr::value(Some(comment.comment_id)),
        )
        .filter(gates::Column::GateId.eq(gate.gate_id))
        .filter(gates::Column::Status.eq(entity::GateStatus::Pending))
        .exec(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    if updated.rows_affected == 0 {
        return Err(AppError::Conflict(
            "This gate has already been decided.".into(),
        ));
    }

    let now = Utc::now();
    if input.decision == GateStatus::Approved {
        let next_stage = if let Some(num) = stage.number {
            stages::Entity::find()
                .filter(stages::Column::ProjectId.eq(project_id))
                .filter(stages::Column::IsDeleted.eq(false))
                .filter(stages::Column::Number.gt(num))
                .order_by_asc(stages::Column::Number)
                .one(&txn)
                .await
                .map_err(|e| AppError::Internal(e.to_string()))?
        } else {
            None
        };

        let (actual_end, next_start) = gate_approval_dates(now, next_stage.is_some());

        let mut sam: stages::ActiveModel = stage.into();
        sam.actual_end_at = ActiveValue::Set(Some(to_fixed(actual_end)));
        sam.update(&txn)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;

        if let (Some(ns), Some(start_dt)) = (next_stage, next_start) {
            if ns.actual_start_at.is_none() {
                let mut nam: stages::ActiveModel = ns.into();
                nam.actual_start_at = ActiveValue::Set(Some(to_fixed(start_dt)));
                nam.update(&txn)
                    .await
                    .map_err(|e| AppError::Internal(e.to_string()))?;
            }
        } else {
            // If all stages in the project are now finished, mark project COMPLETED + actual_end_at
            let remaining = stages::Entity::find()
                .filter(stages::Column::ProjectId.eq(project_id))
                .filter(stages::Column::IsDeleted.eq(false))
                .filter(stages::Column::ActualEndAt.is_null())
                .all(&txn)
                .await
                .map_err(|e| AppError::Internal(e.to_string()))?;
            if remaining.is_empty()
                && let Some(proj) = projects::Entity::find_by_id(project_id)
                    .one(&txn)
                    .await
                    .map_err(|e| AppError::Internal(e.to_string()))?
            {
                let mut pam: projects::ActiveModel = proj.into();
                pam.status = ActiveValue::Set(entity::ProjectStatus::Completed);
                pam.actual_end_at = ActiveValue::Set(Some(to_fixed(now)));
                pam.update(&txn)
                    .await
                    .map_err(|e| AppError::Internal(e.to_string()))?;
            }
        }
    } else {
        // Rejected -> spawn a new PENDING gate with max(number) + 1
        let existing_gates = gates::Entity::find()
            .filter(gates::Column::StageId.eq(gate.stage_id))
            .all(&txn)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
        let nums: Vec<Option<i32>> = existing_gates.iter().map(|g| g.number).collect();
        let next_num = derive_next_gate_number(&nums);

        gates::ActiveModel {
            gate_id: ActiveValue::NotSet,
            number: ActiveValue::Set(Some(next_num)),
            stage_id: ActiveValue::Set(gate.stage_id),
            status: ActiveValue::Set(entity::GateStatus::Pending),
            comment_id: ActiveValue::Set(None),
        }
        .insert(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    }

    txn.commit()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))
}

pub async fn get_gate_comments(
    db: &DatabaseConnection,
    user_id: Uuid,
    gate_id: Uuid,
) -> AppResult<Vec<CommentDto>> {
    let project_id = authz::resolve_gate_project(db, gate_id).await?;
    authz::assert_project_access(db, project_id, user_id).await?;

    let gate = gates::Entity::find_by_id(gate_id)
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Gate not found.".into()))?;

    let rows = comments::Entity::find()
        .filter(comments::Column::ParentType.eq(entity::CommentParentType::GateComment))
        .filter(comments::Column::ParentId.eq(gate_id))
        .filter(comments::Column::IsDeleted.eq(false))
        .order_by_asc(comments::Column::CreationDate)
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let filtered: Vec<comments::Model> = rows
        .into_iter()
        .filter(|c| Some(c.comment_id) != gate.comment_id)
        .collect();

    let cids: Vec<Uuid> = filtered.iter().map(|c| c.comment_id).collect();
    let img_rows = if cids.is_empty() {
        vec![]
    } else {
        images::Entity::find()
            .filter(images::Column::ParentType.eq(entity::ImageParentType::GateComment))
            .filter(images::Column::ParentId.is_in(cids))
            .filter(images::Column::IsDeleted.eq(false))
            .all(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    };
    let mut imgs_by_comment: HashMap<Uuid, Vec<ImageDto>> = HashMap::new();
    for img in img_rows {
        imgs_by_comment
            .entry(img.parent_id)
            .or_default()
            .push(ImageDto {
                image_id: img.image_id,
                image_src: img.image_src,
            });
    }

    let mut pids: Vec<Uuid> = filtered.iter().map(|c| c.profile_id).collect();
    pids.sort();
    pids.dedup();
    let profs = if pids.is_empty() {
        vec![]
    } else {
        profiles::Entity::find()
            .filter(profiles::Column::ProfileId.is_in(pids))
            .all(db)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?
    };
    let name_map: HashMap<Uuid, String> = profs
        .into_iter()
        .map(|p| {
            (
                p.profile_id,
                format!("{} {}", p.first_name, p.last_name)
                    .trim()
                    .to_string(),
            )
        })
        .collect();

    Ok(filtered
        .into_iter()
        .map(|c| CommentDto {
            comment_id: c.comment_id,
            creation_date: to_utc(c.creation_date),
            profile_id: c.profile_id,
            author_name: name_map
                .get(&c.profile_id)
                .cloned()
                .unwrap_or_else(|| "Unknown".to_string()),
            description: c.description,
            images: imgs_by_comment.remove(&c.comment_id).unwrap_or_default(),
        })
        .collect())
}

pub async fn create_gate_comment(
    db: &DatabaseConnection,
    supabase_url: &str,
    user_id: Uuid,
    gate_id: Uuid,
    description: &str,
    image_urls: Vec<String>,
) -> AppResult<Uuid> {
    let project_id = authz::resolve_gate_project(db, gate_id).await?;
    authz::assert_project_access(db, project_id, user_id).await?;

    let text = description.trim();
    if text.is_empty() && image_urls.is_empty() {
        return Err(AppError::Validation("Comment cannot be empty.".into()));
    }
    crate::crypto::validate_storage_image_urls(&image_urls, supabase_url)?;

    let gate = gates::Entity::find_by_id(gate_id)
        .one(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Gate not found.".into()))?;

    // Enforce latest gate rule
    let mut stage_gates = gates::Entity::find()
        .filter(gates::Column::StageId.eq(gate.stage_id))
        .all(db)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    stage_gates.sort_by_key(|a| std::cmp::Reverse(a.number));
    if stage_gates.first().map(|g| g.gate_id) != Some(gate_id) {
        return Err(AppError::Forbidden(
            "New comments can only be added to the latest gate.".into(),
        ));
    }

    let txn = db
        .begin()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let created = comments::ActiveModel {
        comment_id: ActiveValue::NotSet,
        creation_date: ActiveValue::NotSet,
        profile_id: ActiveValue::Set(user_id),
        description: ActiveValue::Set(text.to_string()),
        parent_type: ActiveValue::Set(entity::CommentParentType::GateComment),
        parent_id: ActiveValue::Set(gate_id),
        is_deleted: ActiveValue::Set(false),
        deleted_at: ActiveValue::Set(None),
    }
    .insert(&txn)
    .await
    .map_err(|e| AppError::Internal(e.to_string()))?;

    for url in image_urls {
        images::ActiveModel {
            image_id: ActiveValue::NotSet,
            image_src: ActiveValue::Set(url),
            parent_type: ActiveValue::Set(entity::ImageParentType::GateComment),
            parent_id: ActiveValue::Set(created.comment_id),
            is_deleted: ActiveValue::Set(false),
            deleted_at: ActiveValue::Set(None),
        }
        .insert(&txn)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    }

    txn.commit()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

    Ok(created.comment_id)
}
