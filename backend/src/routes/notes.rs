use axum::extract::{Path, State};
use axum::Json;
use chrono::Utc;
use serde::Deserialize;

use crate::error::{AppError, AppResult};
use crate::models::{NoteResponse, Paper};
use crate::services::vault::resolve_safe_path;
use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct SaveNoteRequest {
    pub content: String,
}

pub async fn get_note(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<NoteResponse>> {
    let paper: Paper = sqlx::query_as("SELECT * FROM papers WHERE id = ?")
        .bind(&id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Paper not found".into()))?;

    let abs_path = resolve_safe_path(&state.library_dir, &paper.note_rel_path)?;
    let (content, exists) = if abs_path.exists() {
        let text = tokio::fs::read_to_string(&abs_path).await?;
        (text, true)
    } else {
        (String::new(), false)
    };

    Ok(Json(NoteResponse {
        paper_id: paper.id,
        note_rel_path: paper.note_rel_path,
        content,
        exists,
    }))
}

pub async fn put_note(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<SaveNoteRequest>,
) -> AppResult<Json<NoteResponse>> {
    let paper: Paper = sqlx::query_as("SELECT * FROM papers WHERE id = ?")
        .bind(&id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Paper not found".into()))?;

    let abs_path = resolve_safe_path(&state.library_dir, &paper.note_rel_path)?;
    if let Some(parent) = abs_path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }

    tokio::fs::write(&abs_path, &req.content).await?;

    let now = Utc::now().to_rfc3339();
    sqlx::query("UPDATE papers SET updated_at = ? WHERE id = ?")
        .bind(&now)
        .bind(&id)
        .execute(&state.pool)
        .await?;

    Ok(Json(NoteResponse {
        paper_id: paper.id,
        note_rel_path: paper.note_rel_path,
        content: req.content,
        exists: true,
    }))
}
