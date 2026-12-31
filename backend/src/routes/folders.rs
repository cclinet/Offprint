use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::Utc;
use serde::Deserialize;
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::models::{Folder, FolderWithCount};
use crate::services::vault::{join_rel_path, rename_or_move_folder, resolve_safe_path, validate_segment};
use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct CreateFolderRequest {
    pub name: String,
    pub parent_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateFolderRequest {
    pub name: Option<String>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub parent_id: Option<Option<String>>,
}

#[derive(Debug, Deserialize)]
pub struct DeleteFolderQuery {
    #[serde(default)]
    pub force: bool,
}

fn deserialize_double_option<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    Deserialize::deserialize(deserializer).map(Some)
}

pub async fn list_folders(State(state): State<AppState>) -> AppResult<Json<Vec<FolderWithCount>>> {
    let folders: Vec<Folder> = sqlx::query_as("SELECT * FROM folders ORDER BY rel_path ASC")
        .fetch_all(&state.pool)
        .await?;

    let counts: Vec<(Option<String>, i64)> =
        sqlx::query_as("SELECT folder_id, COUNT(*) FROM papers GROUP BY folder_id")
            .fetch_all(&state.pool)
            .await?;

    let mut count_map = std::collections::HashMap::new();
    for (fid, cnt) in counts {
        if let Some(id) = fid {
            count_map.insert(id, cnt);
        }
    }

    let result = folders
        .into_iter()
        .map(|folder| {
            let paper_count = count_map.get(&folder.id).copied().unwrap_or(0);
            FolderWithCount {
                folder,
                paper_count,
            }
        })
        .collect();

    Ok(Json(result))
}

pub async fn create_folder(
    State(state): State<AppState>,
    Json(req): Json<CreateFolderRequest>,
) -> AppResult<(StatusCode, Json<Folder>)> {
    let safe_name = validate_segment(&req.name)?;

    let parent_rel = if let Some(ref pid) = req.parent_id {
        let parent: Folder = sqlx::query_as("SELECT * FROM folders WHERE id = ?")
            .bind(pid)
            .fetch_optional(&state.pool)
            .await?
            .ok_or_else(|| AppError::NotFound("Parent folder not found".into()))?;
        Some(parent.rel_path)
    } else {
        None
    };

    let rel_path = join_rel_path(parent_rel.as_deref(), &safe_name);
    let abs_path = resolve_safe_path(&state.library_dir, &rel_path)?;

    let exists_in_db: Option<(String,)> =
        sqlx::query_as("SELECT id FROM folders WHERE rel_path = ?")
            .bind(&rel_path)
            .fetch_optional(&state.pool)
            .await?;
    if exists_in_db.is_some() {
        return Err(AppError::Conflict(format!(
            "Folder '{rel_path}' already exists"
        )));
    }

    tokio::fs::create_dir_all(&abs_path).await?;

    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();
    sqlx::query(
        "INSERT INTO folders (id, parent_id, name, rel_path, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(&req.parent_id)
    .bind(&safe_name)
    .bind(&rel_path)
    .bind(&now)
    .bind(&now)
    .execute(&state.pool)
    .await?;

    let folder = Folder {
        id,
        parent_id: req.parent_id,
        name: safe_name,
        rel_path,
        created_at: now.clone(),
        updated_at: now,
    };

    Ok((StatusCode::CREATED, Json(folder)))
}

pub async fn update_folder(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<UpdateFolderRequest>,
) -> AppResult<Json<Folder>> {
    let folder: Folder = sqlx::query_as("SELECT * FROM folders WHERE id = ?")
        .bind(&id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Folder not found".into()))?;

    let target_name = req.name.unwrap_or_else(|| folder.name.clone());
    let target_parent = req.parent_id.unwrap_or_else(|| folder.parent_id.clone());

    let updated =
        rename_or_move_folder(&state.pool, &state.library_dir, &folder, &target_name, target_parent)
            .await?;

    Ok(Json(updated))
}

pub async fn delete_folder(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(query): Query<DeleteFolderQuery>,
) -> AppResult<StatusCode> {
    let folder: Folder = sqlx::query_as("SELECT * FROM folders WHERE id = ?")
        .bind(&id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Folder not found".into()))?;

    if !query.force {
        let child_count: (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM folders WHERE parent_id = ?")
                .bind(&id)
                .fetch_one(&state.pool)
                .await?;
        let paper_count: (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM papers WHERE folder_id = ?")
                .bind(&id)
                .fetch_one(&state.pool)
                .await?;

        if child_count.0 > 0 || paper_count.0 > 0 {
            return Err(AppError::Conflict(
                "Folder is not empty. Pass ?force=true to delete recursively.".into(),
            ));
        }
    }

    let abs_path = resolve_safe_path(&state.library_dir, &folder.rel_path)?;
    if abs_path.exists() {
        tokio::fs::remove_dir_all(&abs_path).await?;
    }

    sqlx::query("DELETE FROM folders WHERE id = ?")
        .bind(&id)
        .execute(&state.pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}
