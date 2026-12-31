use axum::extract::State;
use axum::Json;
use serde_json::{json, Value};

use crate::error::AppResult;
use crate::models::SyncReport;
use crate::services::vault::sync_vault;
use crate::AppState;

pub async fn health() -> Json<Value> {
    Json(json!({ "status": "ok" }))
}

pub async fn sync(State(state): State<AppState>) -> AppResult<Json<SyncReport>> {
    let report = sync_vault(&state.pool, &state.library_dir).await?;
    Ok(Json(report))
}
