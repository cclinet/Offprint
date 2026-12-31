use std::collections::HashMap;

use axum::extract::{Multipart, Path, Query, Request, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::Response;
use axum::Json;
use chrono::Utc;
use serde::Deserialize;
use tower_http::services::ServeFile;
use tower::ServiceExt;
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::models::{Folder, Paper, PaperDetail, PaperLinkView, PaperSummary, Tag};
use crate::services::downloader::{download_pdf, save_uploaded_pdf};
use crate::services::vault::{join_rel_path, move_or_rename_paper, resolve_safe_path};
use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct ListPapersQuery {
    pub folder_id: Option<String>,
    #[serde(default = "default_true")]
    pub recursive: bool,
    pub tag_id: Option<String>,
    pub q: Option<String>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Deserialize)]
pub struct ImportUrlRequest {
    pub url: String,
    pub folder_id: Option<String>,
    pub title: Option<String>,
    pub authors: Option<String>,
    pub year: Option<i64>,
    #[serde(default)]
    pub tag_ids: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdatePaperRequest {
    pub title: Option<String>,
    pub authors: Option<String>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub year: Option<Option<i64>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub folder_id: Option<Option<String>>,
    pub file_stem: Option<String>,
    pub last_read_page: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct ReorderPapersRequest {
    pub paper_ids: Vec<String>,
}

fn deserialize_double_option<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    Deserialize::deserialize(deserializer).map(Some)
}

pub async fn list_papers(
    State(state): State<AppState>,
    Query(query): Query<ListPapersQuery>,
) -> AppResult<Json<Vec<PaperSummary>>> {
    let mut papers: Vec<Paper> =
        sqlx::query_as("SELECT * FROM papers ORDER BY sort_order ASC, updated_at DESC, created_at DESC")
            .fetch_all(&state.pool)
            .await?;

    // Folder filter
    if let Some(ref fid) = query.folder_id {
        if fid == "root" {
            papers.retain(|p| p.folder_id.is_none());
        } else if query.recursive {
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
        } else {
            papers.retain(|p| p.folder_id.as_deref() == Some(fid.as_str()));
        }
    }

    // Tag filter
    if let Some(ref tid) = query.tag_id {
        let tagged_ids: Vec<(String,)> =
            sqlx::query_as("SELECT paper_id FROM paper_tags WHERE tag_id = ?")
                .bind(tid)
                .fetch_all(&state.pool)
                .await?;
        let set: std::collections::HashSet<String> =
            tagged_ids.into_iter().map(|(id,)| id).collect();
        papers.retain(|p| set.contains(&p.id));
    }

    // Search filter
    if let Some(ref q) = query.q {
        let needle = q.trim().to_lowercase();
        if !needle.is_empty() {
            papers.retain(|p| {
                p.title.to_lowercase().contains(&needle)
                    || p.authors.to_lowercase().contains(&needle)
                    || p.file_stem.to_lowercase().contains(&needle)
            });
        }
    }

    // Batch load tags for all papers
    let tag_rows: Vec<(String, String, String, String, String)> = sqlx::query_as(
        r#"SELECT pt.paper_id, t.id, t.name, t.color, t.created_at
           FROM paper_tags pt
           JOIN tags t ON t.id = pt.tag_id
           ORDER BY t.name ASC"#,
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

    // Batch load link counts
    let link_rows: Vec<(String, String)> =
        sqlx::query_as("SELECT source_paper_id, target_paper_id FROM paper_links")
            .fetch_all(&state.pool)
            .await?;
    let mut link_counts: HashMap<String, i64> = HashMap::new();
    for (src, dst) in link_rows {
        *link_counts.entry(src).or_insert(0) += 1;
        *link_counts.entry(dst).or_insert(0) += 1;
    }

    let summaries = papers
        .into_iter()
        .map(|paper| {
            let has_note = resolve_safe_path(&state.library_dir, &paper.note_rel_path)
                .map(|p| p.exists())
                .unwrap_or(false);
            let tags = tags_by_paper.remove(&paper.id).unwrap_or_default();
            let link_count = link_counts.get(&paper.id).copied().unwrap_or(0);
            PaperSummary {
                paper,
                tags,
                has_note,
                link_count,
            }
        })
        .collect();

    Ok(Json(summaries))
}

pub async fn import_paper_from_url(
    State(state): State<AppState>,
    Json(req): Json<ImportUrlRequest>,
) -> AppResult<(StatusCode, Json<PaperDetail>)> {
    let folder_rel = if let Some(ref fid) = req.folder_id {
        let folder: Folder = sqlx::query_as("SELECT * FROM folders WHERE id = ?")
            .bind(fid)
            .fetch_optional(&state.pool)
            .await?
            .ok_or_else(|| AppError::NotFound("Target folder not found".into()))?;
        Some(folder.rel_path)
    } else {
        None
    };

    let dest_dir = match folder_rel.as_deref() {
        Some(rel) => resolve_safe_path(&state.library_dir, rel)?,
        None => state.library_dir.clone(),
    };

    let downloaded = download_pdf(
        &req.url,
        &dest_dir,
        req.title.as_deref(),
        req.authors.as_deref(),
    )
    .await?;

    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();
    let pdf_rel_path = join_rel_path(folder_rel.as_deref(), &format!("{}.pdf", downloaded.file_stem));
    let note_rel_path = join_rel_path(folder_rel.as_deref(), &format!("{}.md", downloaded.file_stem));

    let insert_res: AppResult<()> = async {
        let mut tx = state.pool.begin().await?;
        let min_order: (Option<i64>,) = sqlx::query_as("SELECT MIN(sort_order) FROM papers")
            .fetch_one(&mut *tx)
            .await?;
        let next_order = min_order.0.unwrap_or(1) - 1;
        sqlx::query(
            r#"INSERT INTO papers (
                id, folder_id, title, authors, year, source_url,
                file_stem, pdf_rel_path, note_rel_path, file_size,
                page_count, last_read_page, sort_order, converted_md_rel_path,
                conversion_status, created_at, updated_at
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 1, ?, NULL, 'none', ?, ?)"#,
        )
        .bind(&id)
        .bind(&req.folder_id)
        .bind(&downloaded.title)
        .bind(&downloaded.authors)
        .bind(req.year)
        .bind(&downloaded.normalized_url)
        .bind(&downloaded.file_stem)
        .bind(&pdf_rel_path)
        .bind(&note_rel_path)
        .bind(downloaded.file_size)
        .bind(downloaded.page_count)
        .bind(next_order)
        .bind(&now)
        .bind(&now)
        .execute(&mut *tx)
        .await?;

        for tid in &req.tag_ids {
            sqlx::query("INSERT OR IGNORE INTO paper_tags (paper_id, tag_id) VALUES (?, ?)")
                .bind(&id)
                .bind(tid)
                .execute(&mut *tx)
                .await?;
        }

        tx.commit().await?;
        Ok(())
    }
    .await;

    if let Err(err) = insert_res {
        let _ = tokio::fs::remove_file(&downloaded.abs_path).await;
        return Err(err);
    }

    let detail = load_paper_detail(&state, &id).await?;
    Ok((StatusCode::CREATED, Json(detail)))
}

pub async fn upload_paper(
    State(state): State<AppState>,
    mut multipart: Multipart,
) -> AppResult<(StatusCode, Json<PaperDetail>)> {
    let mut file_bytes: Option<Vec<u8>> = None;
    let mut original_filename: Option<String> = None;
    let mut folder_id: Option<String> = None;
    let mut title: Option<String> = None;
    let mut authors: Option<String> = None;
    let mut year: Option<i64> = None;
    let mut tag_ids: Vec<String> = Vec::new();

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("Invalid multipart payload: {e}")))?
    {
        let name = field.name().unwrap_or("").to_string();
        match name.as_str() {
            "file" => {
                original_filename = field.file_name().map(ToString::to_string);
                let data = field
                    .bytes()
                    .await
                    .map_err(|e| AppError::BadRequest(format!("Failed to read file: {e}")))?;
                file_bytes = Some(data.to_vec());
            }
            "folder_id" => {
                let text = field.text().await.unwrap_or_default();
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    folder_id = Some(trimmed.to_string());
                }
            }
            "title" => {
                let text = field.text().await.unwrap_or_default();
                if !text.trim().is_empty() {
                    title = Some(text);
                }
            }
            "authors" => {
                let text = field.text().await.unwrap_or_default();
                if !text.trim().is_empty() {
                    authors = Some(text);
                }
            }
            "year" => {
                let text = field.text().await.unwrap_or_default();
                if let Ok(parsed) = text.trim().parse::<i64>() {
                    year = Some(parsed);
                }
            }
            "tag_ids" => {
                let text = field.text().await.unwrap_or_default();
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    if let Ok(parsed) = serde_json::from_str::<Vec<String>>(trimmed) {
                        tag_ids = parsed;
                    } else {
                        tag_ids = trimmed
                            .split(',')
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(ToString::to_string)
                            .collect();
                    }
                }
            }
            _ => {}
        }
    }

    let bytes = file_bytes.ok_or_else(|| AppError::BadRequest("Missing 'file' field".into()))?;
    if bytes.is_empty() {
        return Err(AppError::BadRequest("Uploaded file is empty".into()));
    }

    let folder_rel = if let Some(ref fid) = folder_id {
        let folder: Folder = sqlx::query_as("SELECT * FROM folders WHERE id = ?")
            .bind(fid)
            .fetch_optional(&state.pool)
            .await?
            .ok_or_else(|| AppError::NotFound("Target folder not found".into()))?;
        Some(folder.rel_path)
    } else {
        None
    };

    let dest_dir = match folder_rel.as_deref() {
        Some(rel) => resolve_safe_path(&state.library_dir, rel)?,
        None => state.library_dir.clone(),
    };

    let saved = save_uploaded_pdf(
        &bytes,
        original_filename.as_deref(),
        &dest_dir,
        title.as_deref(),
        authors.as_deref(),
    )
    .await?;

    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();
    let pdf_rel_path = join_rel_path(folder_rel.as_deref(), &format!("{}.pdf", saved.file_stem));
    let note_rel_path = join_rel_path(folder_rel.as_deref(), &format!("{}.md", saved.file_stem));

    let insert_res: AppResult<()> = async {
        let mut tx = state.pool.begin().await?;
        let min_order: (Option<i64>,) = sqlx::query_as("SELECT MIN(sort_order) FROM papers")
            .fetch_one(&mut *tx)
            .await?;
        let next_order = min_order.0.unwrap_or(1) - 1;
        sqlx::query(
            r#"INSERT INTO papers (
                id, folder_id, title, authors, year, source_url,
                file_stem, pdf_rel_path, note_rel_path, file_size,
                page_count, last_read_page, sort_order, converted_md_rel_path,
                conversion_status, created_at, updated_at
            ) VALUES (?, ?, ?, ?, ?, NULL, ?, ?, ?, ?, ?, 1, ?, NULL, 'none', ?, ?)"#,
        )
        .bind(&id)
        .bind(&folder_id)
        .bind(&saved.title)
        .bind(&saved.authors)
        .bind(year)
        .bind(&saved.file_stem)
        .bind(&pdf_rel_path)
        .bind(&note_rel_path)
        .bind(saved.file_size)
        .bind(saved.page_count)
        .bind(next_order)
        .bind(&now)
        .bind(&now)
        .execute(&mut *tx)
        .await?;

        for tid in &tag_ids {
            sqlx::query("INSERT OR IGNORE INTO paper_tags (paper_id, tag_id) VALUES (?, ?)")
                .bind(&id)
                .bind(tid)
                .execute(&mut *tx)
                .await?;
        }

        tx.commit().await?;
        Ok(())
    }
    .await;

    if let Err(err) = insert_res {
        let _ = tokio::fs::remove_file(&saved.abs_path).await;
        return Err(err);
    }

    let detail = load_paper_detail(&state, &id).await?;
    Ok((StatusCode::CREATED, Json(detail)))
}

pub async fn reorder_papers(
    State(state): State<AppState>,
    Json(req): Json<ReorderPapersRequest>,
) -> AppResult<StatusCode> {
    if req.paper_ids.is_empty() {
        return Ok(StatusCode::NO_CONTENT);
    }

    let mut tx = state.pool.begin().await?;

    // Normalize all papers first so every paper has a distinct sequential slot
    let all_ordered: Vec<(String,)> = sqlx::query_as(
        "SELECT id FROM papers ORDER BY sort_order ASC, updated_at DESC, created_at DESC",
    )
    .fetch_all(&mut *tx)
    .await?;

    let mut current_pos: HashMap<String, i64> = HashMap::with_capacity(all_ordered.len());
    for (idx, (pid,)) in all_ordered.into_iter().enumerate() {
        let order = idx as i64;
        sqlx::query("UPDATE papers SET sort_order = ? WHERE id = ?")
            .bind(order)
            .bind(&pid)
            .execute(&mut *tx)
            .await?;
        current_pos.insert(pid, order);
    }

    // Collect the existing slots owned by the submitted paper_ids, sort ascending,
    // and reassign them in the new requested order (preserves relative order of other papers).
    let valid_ids: Vec<&String> = req
        .paper_ids
        .iter()
        .filter(|id| current_pos.contains_key(*id))
        .collect();
    let mut slots: Vec<i64> = valid_ids.iter().map(|id| current_pos[*id]).collect();
    slots.sort_unstable();

    for (pid, new_slot) in valid_ids.into_iter().zip(slots.into_iter()) {
        sqlx::query("UPDATE papers SET sort_order = ? WHERE id = ?")
            .bind(new_slot)
            .bind(pid)
            .execute(&mut *tx)
            .await?;
    }

    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn get_paper(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<PaperDetail>> {
    let detail = load_paper_detail(&state, &id).await?;
    Ok(Json(detail))
}

pub async fn update_paper(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<UpdatePaperRequest>,
) -> AppResult<Json<PaperDetail>> {
    let paper: Paper = sqlx::query_as("SELECT * FROM papers WHERE id = ?")
        .bind(&id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Paper not found".into()))?;

    let target_folder_id = req.folder_id.unwrap_or_else(|| paper.folder_id.clone());
    let target_stem = req
        .file_stem
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let (new_stem, new_pdf_rel, new_note_rel, new_conv_rel) = move_or_rename_paper(
        &state.pool,
        &state.library_dir,
        &paper,
        target_folder_id.clone(),
        target_stem,
    )
    .await?;

    let new_title = req
        .title
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .unwrap_or(paper.title);
    let new_authors = req.authors.unwrap_or(paper.authors);
    let new_year = req.year.unwrap_or(paper.year);
    let new_last_page = req.last_read_page.unwrap_or(paper.last_read_page).max(1);
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        r#"UPDATE papers SET
            folder_id = ?, title = ?, authors = ?, year = ?,
            file_stem = ?, pdf_rel_path = ?, note_rel_path = ?,
            converted_md_rel_path = ?, last_read_page = ?, updated_at = ?
           WHERE id = ?"#,
    )
    .bind(&target_folder_id)
    .bind(&new_title)
    .bind(&new_authors)
    .bind(new_year)
    .bind(&new_stem)
    .bind(&new_pdf_rel)
    .bind(&new_note_rel)
    .bind(&new_conv_rel)
    .bind(new_last_page)
    .bind(&now)
    .bind(&id)
    .execute(&state.pool)
    .await?;

    let detail = load_paper_detail(&state, &id).await?;
    Ok(Json(detail))
}

pub async fn delete_paper(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<StatusCode> {
    let paper: Paper = sqlx::query_as("SELECT * FROM papers WHERE id = ?")
        .bind(&id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Paper not found".into()))?;

    // Remove PDF, Note, and any reserved converted/translation artifacts
    for rel in [
        Some(paper.pdf_rel_path.as_str()),
        Some(paper.note_rel_path.as_str()),
        paper.converted_md_rel_path.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        if let Ok(abs) = resolve_safe_path(&state.library_dir, rel) {
            if abs.exists() {
                let _ = tokio::fs::remove_file(abs).await;
            }
        }
    }

    let trans_paths: Vec<(Option<String>,)> =
        sqlx::query_as("SELECT output_rel_path FROM paper_translations WHERE paper_id = ?")
            .bind(&id)
            .fetch_all(&state.pool)
            .await?;
    for (out_opt,) in trans_paths {
        if let Some(rel) = out_opt {
            if let Ok(abs) = resolve_safe_path(&state.library_dir, &rel) {
                if abs.exists() {
                    let _ = tokio::fs::remove_file(abs).await;
                }
            }
        }
    }

    sqlx::query("DELETE FROM papers WHERE id = ?")
        .bind(&id)
        .execute(&state.pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn serve_paper_pdf(
    State(state): State<AppState>,
    Path(id): Path<String>,
    req: Request,
) -> AppResult<Response> {
    let paper: Paper = sqlx::query_as("SELECT * FROM papers WHERE id = ?")
        .bind(&id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Paper not found".into()))?;

    let abs_path = resolve_safe_path(&state.library_dir, &paper.pdf_rel_path)?;
    if !abs_path.exists() {
        return Err(AppError::NotFound("PDF file missing on disk".into()));
    }

    let mut resp = ServeFile::new(abs_path)
        .oneshot(req)
        .await
        .map_err(|e| AppError::Internal(format!("Failed to serve PDF: {e}")))?;

    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/pdf"),
    );

    Ok(resp.map(axum::body::Body::new))
}

pub async fn load_paper_detail(state: &AppState, id: &str) -> AppResult<PaperDetail> {
    let paper: Paper = sqlx::query_as("SELECT * FROM papers WHERE id = ?")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Paper not found".into()))?;

    let tags: Vec<Tag> = sqlx::query_as(
        r#"SELECT t.* FROM tags t
           JOIN paper_tags pt ON pt.tag_id = t.id
           WHERE pt.paper_id = ?
           ORDER BY t.name ASC"#,
    )
    .bind(id)
    .fetch_all(&state.pool)
    .await?;

    let links = load_paper_links(&state.pool, id).await?;

    let has_note = resolve_safe_path(&state.library_dir, &paper.note_rel_path)
        .map(|p| p.exists())
        .unwrap_or(false);

    Ok(PaperDetail {
        paper,
        tags,
        links,
        has_note,
    })
}

pub async fn load_paper_links(
    pool: &sqlx::SqlitePool,
    paper_id: &str,
) -> AppResult<Vec<PaperLinkView>> {
    let outgoing: Vec<(String, String, String, String, String, bool, String, String)> = sqlx::query_as(
        r#"SELECT l.id, l.source_paper_id, l.target_paper_id, l.relation_type, l.note, l.bidirectional, l.created_at, p.title
           FROM paper_links l
           JOIN papers p ON p.id = l.target_paper_id
           WHERE l.source_paper_id = ?
           ORDER BY l.created_at DESC"#,
    )
    .bind(paper_id)
    .fetch_all(pool)
    .await?;

    let incoming: Vec<(String, String, String, String, String, bool, String, String)> = sqlx::query_as(
        r#"SELECT l.id, l.source_paper_id, l.target_paper_id, l.relation_type, l.note, l.bidirectional, l.created_at, p.title
           FROM paper_links l
           JOIN papers p ON p.id = l.source_paper_id
           WHERE l.target_paper_id = ?
           ORDER BY l.created_at DESC"#,
    )
    .bind(paper_id)
    .fetch_all(pool)
    .await?;

    let mut views = Vec::with_capacity(outgoing.len() + incoming.len());
    for (
        id,
        source_paper_id,
        target_paper_id,
        relation_type,
        note,
        bidirectional,
        created_at,
        peer_title,
    ) in outgoing
    {
        views.push(PaperLinkView {
            id,
            source_paper_id,
            peer_paper_id: target_paper_id.clone(),
            target_paper_id,
            relation_type,
            note,
            bidirectional,
            created_at,
            peer_title,
            direction: if bidirectional {
                "bidirectional".into()
            } else {
                "outgoing".into()
            },
        });
    }
    for (
        id,
        source_paper_id,
        target_paper_id,
        relation_type,
        note,
        bidirectional,
        created_at,
        peer_title,
    ) in incoming
    {
        views.push(PaperLinkView {
            id,
            peer_paper_id: source_paper_id.clone(),
            source_paper_id,
            target_paper_id,
            relation_type,
            note,
            bidirectional,
            created_at,
            peer_title,
            direction: if bidirectional {
                "bidirectional".into()
            } else {
                "incoming".into()
            },
        });
    }

    Ok(views)
}
