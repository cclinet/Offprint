use std::collections::HashMap;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::Utc;
use serde::Deserialize;
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::models::{Tag, TagWithCount};
use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct CreateTagRequest {
    pub name: String,
    pub color: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateTagRequest {
    pub name: Option<String>,
    pub color: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SetPaperTagsRequest {
    pub tag_ids: Vec<String>,
}

pub async fn list_tags(State(state): State<AppState>) -> AppResult<Json<Vec<TagWithCount>>> {
    let tags: Vec<Tag> = sqlx::query_as("SELECT * FROM tags ORDER BY name ASC")
        .fetch_all(&state.pool)
        .await?;

    let counts: Vec<(String, i64)> =
        sqlx::query_as("SELECT tag_id, COUNT(*) FROM paper_tags GROUP BY tag_id")
            .fetch_all(&state.pool)
            .await?;

    let count_map: HashMap<String, i64> = counts.into_iter().collect();

    let result = tags
        .into_iter()
        .map(|tag| {
            let paper_count = count_map.get(&tag.id).copied().unwrap_or(0);
            TagWithCount { tag, paper_count }
        })
        .collect();

    Ok(Json(result))
}

pub async fn create_tag(
    State(state): State<AppState>,
    Json(req): Json<CreateTagRequest>,
) -> AppResult<(StatusCode, Json<Tag>)> {
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::BadRequest("Tag name cannot be empty".into()));
    }
    let color = req
        .color
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty())
        .unwrap_or_else(|| "#6366f1".to_string());

    let existing: Option<(String,)> = sqlx::query_as("SELECT id FROM tags WHERE name = ?")
        .bind(&name)
        .fetch_optional(&state.pool)
        .await?;
    if existing.is_some() {
        return Err(AppError::Conflict(format!("Tag '{name}' already exists")));
    }

    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();
    sqlx::query("INSERT INTO tags (id, name, color, created_at) VALUES (?, ?, ?, ?)")
        .bind(&id)
        .bind(&name)
        .bind(&color)
        .bind(&now)
        .execute(&state.pool)
        .await?;

    Ok((
        StatusCode::CREATED,
        Json(Tag {
            id,
            name,
            color,
            created_at: now,
        }),
    ))
}

pub async fn update_tag(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<UpdateTagRequest>,
) -> AppResult<Json<Tag>> {
    let tag: Tag = sqlx::query_as("SELECT * FROM tags WHERE id = ?")
        .bind(&id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Tag not found".into()))?;

    let new_name = req
        .name
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or(tag.name);
    let new_color = req
        .color
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty())
        .unwrap_or(tag.color);

    sqlx::query("UPDATE tags SET name = ?, color = ? WHERE id = ?")
        .bind(&new_name)
        .bind(&new_color)
        .bind(&id)
        .execute(&state.pool)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref db_err) if db_err.is_unique_violation() => {
                AppError::Conflict(format!("Tag '{new_name}' already exists"))
            }
            other => AppError::Database(other),
        })?;

    Ok(Json(Tag {
        id: tag.id,
        name: new_name,
        color: new_color,
        created_at: tag.created_at,
    }))
}

pub async fn delete_tag(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<StatusCode> {
    let res = sqlx::query("DELETE FROM tags WHERE id = ?")
        .bind(&id)
        .execute(&state.pool)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound("Tag not found".into()));
    }
    Ok(StatusCode::NO_CONTENT)
}

pub async fn set_paper_tags(
    State(state): State<AppState>,
    Path(paper_id): Path<String>,
    Json(req): Json<SetPaperTagsRequest>,
) -> AppResult<Json<Vec<Tag>>> {
    let exists: Option<(String,)> = sqlx::query_as("SELECT id FROM papers WHERE id = ?")
        .bind(&paper_id)
        .fetch_optional(&state.pool)
        .await?;
    if exists.is_none() {
        return Err(AppError::NotFound("Paper not found".into()));
    }

    let mut tx = state.pool.begin().await?;
    sqlx::query("DELETE FROM paper_tags WHERE paper_id = ?")
        .bind(&paper_id)
        .execute(&mut *tx)
        .await?;

    for tid in &req.tag_ids {
        sqlx::query("INSERT OR IGNORE INTO paper_tags (paper_id, tag_id) VALUES (?, ?)")
            .bind(&paper_id)
            .bind(tid)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;

    let tags: Vec<Tag> = sqlx::query_as(
        r#"SELECT t.* FROM tags t
           JOIN paper_tags pt ON pt.tag_id = t.id
           WHERE pt.paper_id = ?
           ORDER BY t.name ASC"#,
    )
    .bind(&paper_id)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(tags))
}
