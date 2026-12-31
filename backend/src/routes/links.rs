use std::collections::{HashMap, HashSet};

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::Utc;
use serde::Deserialize;
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::models::{Folder, GraphEdge, GraphNode, GraphResponse, Paper, PaperLink, PaperLinkView, Tag};
use crate::routes::papers::load_paper_links;
use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct CreateLinkRequest {
    pub source_paper_id: String,
    pub target_paper_id: String,
    pub relation_type: Option<String>,
    pub note: Option<String>,
    #[serde(default)]
    pub bidirectional: bool,
}

#[derive(Debug, Deserialize)]
pub struct UpdateLinkRequest {
    pub source_paper_id: Option<String>,
    pub target_paper_id: Option<String>,
    pub relation_type: Option<String>,
    pub note: Option<String>,
    pub bidirectional: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct GraphQuery {
    pub folder_id: Option<String>,
    pub tag_id: Option<String>,
}

pub async fn get_paper_links(
    State(state): State<AppState>,
    Path(paper_id): Path<String>,
) -> AppResult<Json<Vec<PaperLinkView>>> {
    let exists: Option<(String,)> = sqlx::query_as("SELECT id FROM papers WHERE id = ?")
        .bind(&paper_id)
        .fetch_optional(&state.pool)
        .await?;
    if exists.is_none() {
        return Err(AppError::NotFound("Paper not found".into()));
    }

    let links = load_paper_links(&state.pool, &paper_id).await?;
    Ok(Json(links))
}

pub async fn create_link(
    State(state): State<AppState>,
    Json(req): Json<CreateLinkRequest>,
) -> AppResult<(StatusCode, Json<PaperLink>)> {
    if req.source_paper_id == req.target_paper_id {
        return Err(AppError::BadRequest(
            "Cannot link a paper to itself".into(),
        ));
    }

    let src_exists: Option<(String,)> = sqlx::query_as("SELECT id FROM papers WHERE id = ?")
        .bind(&req.source_paper_id)
        .fetch_optional(&state.pool)
        .await?;
    if src_exists.is_none() {
        return Err(AppError::NotFound("Source paper not found".into()));
    }

    let dst_exists: Option<(String,)> = sqlx::query_as("SELECT id FROM papers WHERE id = ?")
        .bind(&req.target_paper_id)
        .fetch_optional(&state.pool)
        .await?;
    if dst_exists.is_none() {
        return Err(AppError::NotFound("Target paper not found".into()));
    }

    let relation_type = req
        .relation_type
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "related".to_string());
    let note = req.note.unwrap_or_default();

    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        "INSERT INTO paper_links (id, source_paper_id, target_paper_id, relation_type, note, bidirectional, created_at) VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(&req.source_paper_id)
    .bind(&req.target_paper_id)
    .bind(&relation_type)
    .bind(&note)
    .bind(req.bidirectional)
    .bind(&now)
    .execute(&state.pool)
    .await
    .map_err(|e| match e {
        sqlx::Error::Database(ref db_err) if db_err.is_unique_violation() => {
            AppError::Conflict("This relation between the two papers already exists".into())
        }
        other => AppError::Database(other),
    })?;

    Ok((
        StatusCode::CREATED,
        Json(PaperLink {
            id,
            source_paper_id: req.source_paper_id,
            target_paper_id: req.target_paper_id,
            relation_type,
            note,
            bidirectional: req.bidirectional,
            created_at: now,
        }),
    ))
}

pub async fn update_link(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<UpdateLinkRequest>,
) -> AppResult<Json<PaperLink>> {
    let link: PaperLink = sqlx::query_as("SELECT * FROM paper_links WHERE id = ?")
        .bind(&id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Link not found".into()))?;

    let source_paper_id = req.source_paper_id.unwrap_or(link.source_paper_id);
    let target_paper_id = req.target_paper_id.unwrap_or(link.target_paper_id);
    if source_paper_id == target_paper_id {
        return Err(AppError::BadRequest(
            "Cannot link a paper to itself".into(),
        ));
    }

    let relation_type = req
        .relation_type
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or(link.relation_type);
    let note = req.note.unwrap_or(link.note);
    let bidirectional = req.bidirectional.unwrap_or(link.bidirectional);

    sqlx::query(
        "UPDATE paper_links SET source_paper_id = ?, target_paper_id = ?, relation_type = ?, note = ?, bidirectional = ? WHERE id = ?",
    )
    .bind(&source_paper_id)
    .bind(&target_paper_id)
    .bind(&relation_type)
    .bind(&note)
    .bind(bidirectional)
    .bind(&id)
    .execute(&state.pool)
    .await
    .map_err(|e| match e {
        sqlx::Error::Database(ref db_err) if db_err.is_unique_violation() => {
            AppError::Conflict("Duplicate link relation".into())
        }
        other => AppError::Database(other),
    })?;

    Ok(Json(PaperLink {
        id: link.id,
        source_paper_id,
        target_paper_id,
        relation_type,
        note,
        bidirectional,
        created_at: link.created_at,
    }))
}

pub async fn delete_link(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<StatusCode> {
    let res = sqlx::query("DELETE FROM paper_links WHERE id = ?")
        .bind(&id)
        .execute(&state.pool)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound("Link not found".into()));
    }
    Ok(StatusCode::NO_CONTENT)
}

pub async fn get_graph(
    State(state): State<AppState>,
    Query(query): Query<GraphQuery>,
) -> AppResult<Json<GraphResponse>> {
    let mut papers: Vec<Paper> = sqlx::query_as("SELECT * FROM papers ORDER BY created_at DESC")
        .fetch_all(&state.pool)
        .await?;

    if let Some(ref fid) = query.folder_id {
        if fid == "root" {
            papers.retain(|p| p.folder_id.is_none());
        } else {
            let folder: Option<Folder> = sqlx::query_as("SELECT * FROM folders WHERE id = ?")
                .bind(fid)
                .fetch_optional(&state.pool)
                .await?;
            if let Some(folder) = folder {
                let prefix = format!("{}/", folder.rel_path);
                papers.retain(|p| {
                    p.folder_id.as_deref() == Some(fid.as_str())
                        || p.pdf_rel_path.starts_with(&prefix)
                });
            } else {
                papers.clear();
            }
        }
    }

    if let Some(ref tid) = query.tag_id {
        let tagged_ids: Vec<(String,)> =
            sqlx::query_as("SELECT paper_id FROM paper_tags WHERE tag_id = ?")
                .bind(tid)
                .fetch_all(&state.pool)
                .await?;
        let set: HashSet<String> = tagged_ids.into_iter().map(|(id,)| id).collect();
        papers.retain(|p| set.contains(&p.id));
    }

    let node_ids: HashSet<String> = papers.iter().map(|p| p.id.clone()).collect();

    let all_links: Vec<PaperLink> = sqlx::query_as("SELECT * FROM paper_links")
        .fetch_all(&state.pool)
        .await?;

    let mut link_counts: HashMap<String, i64> = HashMap::new();
    let mut edges: Vec<GraphEdge> = Vec::new();

    for l in all_links {
        if node_ids.contains(&l.source_paper_id) && node_ids.contains(&l.target_paper_id) {
            *link_counts.entry(l.source_paper_id.clone()).or_insert(0) += 1;
            *link_counts.entry(l.target_paper_id.clone()).or_insert(0) += 1;
            edges.push(GraphEdge {
                id: l.id,
                source: l.source_paper_id,
                target: l.target_paper_id,
                relation_type: l.relation_type,
                note: l.note,
                bidirectional: l.bidirectional,
            });
        }
    }

    let tag_rows: Vec<(String, String, String, String, String)> = sqlx::query_as(
        r#"SELECT pt.paper_id, t.id, t.name, t.color, t.created_at
           FROM paper_tags pt
           JOIN tags t ON t.id = pt.tag_id"#,
    )
    .fetch_all(&state.pool)
    .await?;

    let mut tags_by_paper: HashMap<String, Vec<Tag>> = HashMap::new();
    for (paper_id, id, name, color, created_at) in tag_rows {
        tags_by_paper.entry(paper_id).or_default().push(Tag {
            id,
            name,
            color,
            created_at,
        });
    }

    let nodes = papers
        .into_iter()
        .map(|p| {
            let link_count = link_counts.get(&p.id).copied().unwrap_or(0);
            let tags = tags_by_paper.remove(&p.id).unwrap_or_default();
            GraphNode {
                id: p.id,
                title: p.title,
                authors: p.authors,
                year: p.year,
                folder_id: p.folder_id,
                tags,
                link_count,
            }
        })
        .collect();

    Ok(Json(GraphResponse { nodes, edges }))
}
