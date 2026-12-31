use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

use chrono::Utc;
use sqlx::SqlitePool;
use uuid::Uuid;
use walkdir::WalkDir;

use crate::error::{AppError, AppResult};
use crate::models::{Folder, Paper, SyncReport};
use crate::services::downloader::extract_pdf_metadata;

pub const SYSTEM_DIR: &str = ".offprint";

/// Validate a single folder name or file stem segment.
pub fn validate_segment(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::BadRequest("Name cannot be empty".into()));
    }
    if trimmed == "." || trimmed == ".." || trimmed == SYSTEM_DIR || trimmed.starts_with('.') {
        return Err(AppError::BadRequest(format!("Invalid name: '{trimmed}'")));
    }
    if trimmed.contains('/') || trimmed.contains('\\') || trimmed.contains('\0') {
        return Err(AppError::BadRequest(
            "Name cannot contain path separators or null bytes".into(),
        ));
    }
    Ok(trimmed.to_string())
}

/// Turn an arbitrary paper title or filename into a clean, cross-platform safe file stem.
pub fn sanitize_file_stem(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches(".pdf").trim_end_matches(".PDF");
    let mut out = String::with_capacity(trimmed.len().min(100));
    let mut last_was_sep = false;

    for ch in trimmed.chars() {
        if out.chars().count() >= 100 {
            break;
        }
        let forbidden = matches!(
            ch,
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\0'
        ) || ch.is_control();

        if forbidden || ch.is_whitespace() {
            if !last_was_sep && !out.is_empty() {
                out.push('-');
                last_was_sep = true;
            }
        } else {
            out.push(ch);
            last_was_sep = false;
        }
    }

    let cleaned = out.trim_matches(|c| c == '-' || c == '.' || c == ' ').to_string();
    if cleaned.is_empty() || cleaned == SYSTEM_DIR {
        "paper".to_string()
    } else {
        cleaned
    }
}

pub fn join_rel_path(parent_rel: Option<&str>, name: &str) -> String {
    match parent_rel {
        Some(p) if !p.is_empty() => format!("{p}/{name}"),
        _ => name.to_string(),
    }
}

/// Resolve a POSIX relative path safely inside the vault root.
pub fn resolve_safe_path(root: &Path, rel_path: &str) -> AppResult<PathBuf> {
    let mut full = root.to_path_buf();
    if rel_path.is_empty() {
        return Ok(full);
    }

    for comp in Path::new(rel_path).components() {
        match comp {
            Component::Normal(part) => {
                if part == SYSTEM_DIR {
                    return Err(AppError::BadRequest(
                        "Access to .offprint system directory is forbidden".into(),
                    ));
                }
                full.push(part);
            }
            _ => {
                return Err(AppError::BadRequest(format!(
                    "Invalid relative path: '{rel_path}'"
                )));
            }
        }
    }

    Ok(full)
}

/// Pick a non-colliding file stem inside `dir_abs` (checks `<stem>.pdf`).
pub fn pick_unique_stem(dir_abs: &Path, base_stem: &str) -> String {
    let safe = sanitize_file_stem(base_stem);
    if !dir_abs.join(format!("{safe}.pdf")).exists() {
        return safe;
    }

    for idx in 2..10_000 {
        let candidate = format!("{safe}-{idx}");
        if !dir_abs.join(format!("{candidate}.pdf")).exists() {
            return candidate;
        }
    }
    format!("{safe}-{}", Uuid::new_v4().simple())
}

/// Replace leading `old_prefix` with `new_prefix` for a POSIX relative path.
pub fn rebase_rel_path(path: &str, old_prefix: &str, new_prefix: &str) -> String {
    if path == old_prefix {
        return new_prefix.to_string();
    }
    let with_slash = format!("{old_prefix}/");
    if let Some(rest) = path.strip_prefix(&with_slash) {
        if new_prefix.is_empty() {
            rest.to_string()
        } else {
            format!("{new_prefix}/{rest}")
        }
    } else {
        path.to_string()
    }
}

/// Move or rename a folder on disk and update all descendant folders, papers, and translations in SQLite.
pub async fn rename_or_move_folder(
    pool: &SqlitePool,
    root: &Path,
    folder: &Folder,
    new_name: &str,
    new_parent_id: Option<String>,
) -> AppResult<Folder> {
    let safe_name = validate_segment(new_name)?;

    let new_parent_rel = if let Some(ref pid) = new_parent_id {
        if pid == &folder.id {
            return Err(AppError::BadRequest(
                "Cannot move a folder into itself".into(),
            ));
        }
        let parent: Folder = sqlx::query_as("SELECT * FROM folders WHERE id = ?")
            .bind(pid)
            .fetch_optional(pool)
            .await?
            .ok_or_else(|| AppError::NotFound("Target parent folder not found".into()))?;

        if parent.rel_path == folder.rel_path
            || parent
                .rel_path
                .starts_with(&format!("{}/", folder.rel_path))
        {
            return Err(AppError::BadRequest(
                "Cannot move a folder into one of its descendants".into(),
            ));
        }
        Some(parent.rel_path)
    } else {
        None
    };

    let new_rel = join_rel_path(new_parent_rel.as_deref(), &safe_name);
    if new_rel == folder.rel_path && new_parent_id == folder.parent_id {
        return Ok(folder.clone());
    }

    let old_abs = resolve_safe_path(root, &folder.rel_path)?;
    let new_abs = resolve_safe_path(root, &new_rel)?;

    if new_abs.exists() {
        return Err(AppError::Conflict(format!(
            "Target folder '{new_rel}' already exists"
        )));
    }
    if let Some(parent_dir) = new_abs.parent() {
        tokio::fs::create_dir_all(parent_dir).await?;
    }

    if old_abs.exists() {
        tokio::fs::rename(&old_abs, &new_abs).await?;
    } else {
        tokio::fs::create_dir_all(&new_abs).await?;
    }

    let now = Utc::now().to_rfc3339();
    let old_prefix = folder.rel_path.clone();
    let like_pattern = format!("{old_prefix}/%");

    let db_result: AppResult<()> = async {
        let mut tx = pool.begin().await?;

        sqlx::query(
            "UPDATE folders SET name = ?, parent_id = ?, rel_path = ?, updated_at = ? WHERE id = ?",
        )
        .bind(&safe_name)
        .bind(&new_parent_id)
        .bind(&new_rel)
        .bind(&now)
        .bind(&folder.id)
        .execute(&mut *tx)
        .await?;

        // Update descendant folders
        let descendants: Vec<(String, String)> =
            sqlx::query_as("SELECT id, rel_path FROM folders WHERE rel_path LIKE ?")
                .bind(&like_pattern)
                .fetch_all(&mut *tx)
                .await?;

        for (desc_id, desc_rel) in descendants {
            let updated_rel = rebase_rel_path(&desc_rel, &old_prefix, &new_rel);
            sqlx::query("UPDATE folders SET rel_path = ?, updated_at = ? WHERE id = ?")
                .bind(&updated_rel)
                .bind(&now)
                .bind(&desc_id)
                .execute(&mut *tx)
                .await?;
        }

        // Update papers inside this folder or descendants
        let affected_papers: Vec<(String, String, String, Option<String>)> = sqlx::query_as(
            "SELECT id, pdf_rel_path, note_rel_path, converted_md_rel_path FROM papers WHERE pdf_rel_path LIKE ?",
        )
        .bind(&like_pattern)
        .fetch_all(&mut *tx)
        .await?;

        for (pid, pdf_rel, note_rel, conv_rel) in affected_papers {
            let new_pdf = rebase_rel_path(&pdf_rel, &old_prefix, &new_rel);
            let new_note = rebase_rel_path(&note_rel, &old_prefix, &new_rel);
            let new_conv = conv_rel.map(|c| rebase_rel_path(&c, &old_prefix, &new_rel));
            sqlx::query(
                "UPDATE papers SET pdf_rel_path = ?, note_rel_path = ?, converted_md_rel_path = ?, updated_at = ? WHERE id = ?",
            )
            .bind(&new_pdf)
            .bind(&new_note)
            .bind(&new_conv)
            .bind(&now)
            .bind(&pid)
            .execute(&mut *tx)
            .await?;
        }

        // Update reserved translation output paths
        let affected_trans: Vec<(String, String)> = sqlx::query_as(
            "SELECT id, output_rel_path FROM paper_translations WHERE output_rel_path LIKE ?",
        )
        .bind(&like_pattern)
        .fetch_all(&mut *tx)
        .await?;

        for (tid, out_rel) in affected_trans {
            let new_out = rebase_rel_path(&out_rel, &old_prefix, &new_rel);
            sqlx::query(
                "UPDATE paper_translations SET output_rel_path = ?, updated_at = ? WHERE id = ?",
            )
            .bind(&new_out)
            .bind(&now)
            .bind(&tid)
            .execute(&mut *tx)
            .await?;
        }

        tx.commit().await?;
        Ok(())
    }
    .await;

    if let Err(err) = db_result {
        // Best-effort filesystem rollback
        let _ = tokio::fs::rename(&new_abs, &old_abs).await;
        return Err(err);
    }

    let updated: Folder = sqlx::query_as("SELECT * FROM folders WHERE id = ?")
        .bind(&folder.id)
        .fetch_one(pool)
        .await?;
    Ok(updated)
}

/// Move or rename a paper's files (.pdf, .md, and any reserved converted/translation files).
pub async fn move_or_rename_paper(
    pool: &SqlitePool,
    root: &Path,
    paper: &Paper,
    new_folder_id: Option<String>,
    new_stem_opt: Option<String>,
) -> AppResult<(String, String, String, Option<String>)> {
    let target_folder_rel = if let Some(ref fid) = new_folder_id {
        let folder: Folder = sqlx::query_as("SELECT * FROM folders WHERE id = ?")
            .bind(fid)
            .fetch_optional(pool)
            .await?
            .ok_or_else(|| AppError::NotFound("Target folder not found".into()))?;
        Some(folder.rel_path)
    } else {
        None
    };

    let target_dir_abs = match target_folder_rel.as_deref() {
        Some(rel) => resolve_safe_path(root, rel)?,
        None => root.to_path_buf(),
    };
    tokio::fs::create_dir_all(&target_dir_abs).await?;

    let desired_stem = match new_stem_opt {
        Some(s) => sanitize_file_stem(&s),
        None => paper.file_stem.clone(),
    };

    let same_location =
        new_folder_id == paper.folder_id && desired_stem == paper.file_stem;
    if same_location {
        return Ok((
            paper.file_stem.clone(),
            paper.pdf_rel_path.clone(),
            paper.note_rel_path.clone(),
            paper.converted_md_rel_path.clone(),
        ));
    }

    let final_stem = pick_unique_stem(&target_dir_abs, &desired_stem);
    let new_pdf_rel = join_rel_path(target_folder_rel.as_deref(), &format!("{final_stem}.pdf"));
    let new_note_rel = join_rel_path(target_folder_rel.as_deref(), &format!("{final_stem}.md"));

    let old_pdf_abs = resolve_safe_path(root, &paper.pdf_rel_path)?;
    let new_pdf_abs = resolve_safe_path(root, &new_pdf_rel)?;
    let old_note_abs = resolve_safe_path(root, &paper.note_rel_path)?;
    let new_note_abs = resolve_safe_path(root, &new_note_rel)?;

    if old_pdf_abs.exists() {
        tokio::fs::rename(&old_pdf_abs, &new_pdf_abs).await?;
    }
    if old_note_abs.exists() {
        if let Err(err) = tokio::fs::rename(&old_note_abs, &new_note_abs).await {
            let _ = tokio::fs::rename(&new_pdf_abs, &old_pdf_abs).await;
            return Err(err.into());
        }
    }

    let new_conv_rel = if let Some(ref old_conv) = paper.converted_md_rel_path {
        let old_conv_abs = resolve_safe_path(root, old_conv)?;
        let candidate = join_rel_path(
            target_folder_rel.as_deref(),
            &format!("{final_stem}.converted.md"),
        );
        let new_conv_abs = resolve_safe_path(root, &candidate)?;
        if old_conv_abs.exists() {
            let _ = tokio::fs::rename(&old_conv_abs, &new_conv_abs).await;
        }
        Some(candidate)
    } else {
        None
    };

    // Move any reserved translation files if present
    let translations: Vec<(String, String, String, Option<String>)> = sqlx::query_as(
        "SELECT id, target_lang, format, output_rel_path FROM paper_translations WHERE paper_id = ?",
    )
    .bind(&paper.id)
    .fetch_all(pool)
    .await?;

    let now = Utc::now().to_rfc3339();
    for (tid, lang, fmt, out_rel_opt) in translations {
        if let Some(old_out_rel) = out_rel_opt {
            let ext = if fmt == "pdf" { "pdf" } else { "md" };
            let new_out_rel = join_rel_path(
                target_folder_rel.as_deref(),
                &format!("{final_stem}.{lang}.{ext}"),
            );
            let old_out_abs = resolve_safe_path(root, &old_out_rel)?;
            let new_out_abs = resolve_safe_path(root, &new_out_rel)?;
            if old_out_abs.exists() {
                let _ = tokio::fs::rename(&old_out_abs, &new_out_abs).await;
            }
            sqlx::query(
                "UPDATE paper_translations SET output_rel_path = ?, updated_at = ? WHERE id = ?",
            )
            .bind(&new_out_rel)
            .bind(&now)
            .bind(&tid)
            .execute(pool)
            .await?;
        }
    }

    Ok((final_stem, new_pdf_rel, new_note_rel, new_conv_rel))
}

/// Reconcile the real filesystem vault with SQLite metadata.
pub async fn sync_vault(pool: &SqlitePool, root: &Path) -> AppResult<SyncReport> {
    tokio::fs::create_dir_all(root).await?;
    let now = Utc::now().to_rfc3339();

    let mut disk_dirs: Vec<String> = Vec::new();
    let mut disk_pdfs: Vec<String> = Vec::new();

    for entry in WalkDir::new(root)
        .min_depth(1)
        .into_iter()
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            name != SYSTEM_DIR && !name.starts_with('.')
        })
    {
        let entry = match entry {
            Ok(e) => e,
            Err(_) => continue,
        };
        let rel = match entry.path().strip_prefix(root) {
            Ok(r) => r,
            Err(_) => continue,
        };
        let rel_posix = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy().to_string())
            .collect::<Vec<_>>()
            .join("/");

        if entry.file_type().is_dir() {
            disk_dirs.push(rel_posix);
        } else if entry.file_type().is_file() {
            if entry
                .path()
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("pdf"))
                .unwrap_or(false)
            {
                disk_pdfs.push(rel_posix);
            }
        }
    }

    // Sort dirs by depth so parents are inserted before children
    disk_dirs.sort_by_key(|p| (p.matches('/').count(), p.clone()));

    let existing_folders: Vec<Folder> = sqlx::query_as("SELECT * FROM folders")
        .fetch_all(pool)
        .await?;
    let mut folder_by_rel: HashMap<String, String> = existing_folders
        .iter()
        .map(|f| (f.rel_path.clone(), f.id.clone()))
        .collect();

    let mut folders_added = 0usize;
    for rel in &disk_dirs {
        if folder_by_rel.contains_key(rel) {
            continue;
        }
        let (parent_id, name) = match rel.rsplit_once('/') {
            Some((parent_rel, leaf)) => (folder_by_rel.get(parent_rel).cloned(), leaf.to_string()),
            None => (None, rel.clone()),
        };
        let id = Uuid::new_v4().to_string();
        sqlx::query(
            "INSERT INTO folders (id, parent_id, name, rel_path, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(&parent_id)
        .bind(&name)
        .bind(rel)
        .bind(&now)
        .bind(&now)
        .execute(pool)
        .await?;
        folder_by_rel.insert(rel.clone(), id);
        folders_added += 1;
    }

    let existing_papers: Vec<(String, String)> =
        sqlx::query_as("SELECT id, pdf_rel_path FROM papers")
            .fetch_all(pool)
            .await?;
    let existing_pdf_set: HashSet<String> = existing_papers
        .iter()
        .map(|(_, rel)| rel.clone())
        .collect();

    let mut papers_added = 0usize;
    for pdf_rel in &disk_pdfs {
        if existing_pdf_set.contains(pdf_rel) {
            continue;
        }
        let abs_path = resolve_safe_path(root, pdf_rel)?;
        let file_size = tokio::fs::metadata(&abs_path)
            .await
            .map(|m| m.len() as i64)
            .unwrap_or(0);

        let (parent_rel, filename) = match pdf_rel.rsplit_once('/') {
            Some((p, f)) => (Some(p), f),
            None => (None, pdf_rel.as_str()),
        };
        let folder_id = parent_rel.and_then(|p| folder_by_rel.get(p).cloned());
        let file_stem = filename
            .strip_suffix(".pdf")
            .or_else(|| filename.strip_suffix(".PDF"))
            .unwrap_or(filename)
            .to_string();
        let note_rel = join_rel_path(parent_rel, &format!("{file_stem}.md"));

        let meta = extract_pdf_metadata(&abs_path);
        let title = meta
            .title
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| file_stem.replace(['-', '_'], " "));
        let authors = meta.authors.unwrap_or_default();

        let id = Uuid::new_v4().to_string();
        sqlx::query(
            r#"INSERT INTO papers (
                id, folder_id, title, authors, year, source_url,
                file_stem, pdf_rel_path, note_rel_path, file_size,
                page_count, last_read_page, converted_md_rel_path,
                conversion_status, created_at, updated_at
            ) VALUES (?, ?, ?, ?, NULL, NULL, ?, ?, ?, ?, ?, 1, NULL, 'none', ?, ?)"#,
        )
        .bind(&id)
        .bind(&folder_id)
        .bind(&title)
        .bind(&authors)
        .bind(&file_stem)
        .bind(pdf_rel)
        .bind(&note_rel)
        .bind(file_size)
        .bind(meta.page_count)
        .bind(&now)
        .bind(&now)
        .execute(pool)
        .await?;
        papers_added += 1;
    }

    // Remove DB records for PDFs no longer on disk
    let disk_pdf_set: HashSet<String> = disk_pdfs.into_iter().collect();
    let mut papers_removed = 0usize;
    for (paper_id, pdf_rel) in existing_papers {
        if !disk_pdf_set.contains(&pdf_rel) {
            sqlx::query("DELETE FROM papers WHERE id = ?")
                .bind(&paper_id)
                .execute(pool)
                .await?;
            papers_removed += 1;
        }
    }

    // Remove DB records for folders no longer on disk (deepest first)
    let disk_dir_set: HashSet<String> = disk_dirs.into_iter().collect();
    let mut missing_folders: Vec<Folder> = existing_folders
        .into_iter()
        .filter(|f| !disk_dir_set.contains(&f.rel_path))
        .collect();
    missing_folders.sort_by(|a, b| b.rel_path.matches('/').count().cmp(&a.rel_path.matches('/').count()));

    let mut folders_removed = 0usize;
    for folder in missing_folders {
        let res = sqlx::query("DELETE FROM folders WHERE id = ?")
            .bind(&folder.id)
            .execute(pool)
            .await?;
        if res.rows_affected() > 0 {
            folders_removed += 1;
        }
    }

    Ok(SyncReport {
        folders_added,
        papers_added,
        papers_removed,
        folders_removed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_segment_rejects_traversal() {
        assert!(validate_segment("").is_err());
        assert!(validate_segment("..").is_err());
        assert!(validate_segment(".offprint").is_err());
        assert!(validate_segment(".hidden").is_err());
        assert!(validate_segment("a/b").is_err());
        assert!(validate_segment("a\\b").is_err());
        assert_eq!(validate_segment("  Transformers ").unwrap(), "Transformers");
    }

    #[test]
    fn test_sanitize_file_stem() {
        assert_eq!(
            sanitize_file_stem("Attention Is All You Need: A Survey?.pdf"),
            "Attention-Is-All-You-Need-A-Survey"
        );
        assert_eq!(sanitize_file_stem("   "), "paper");
    }

    #[test]
    fn test_resolve_safe_path_blocks_escape() {
        let root = Path::new("/tmp/vault");
        assert!(resolve_safe_path(root, "../etc/passwd").is_err());
        assert!(resolve_safe_path(root, ".offprint/offprint.db").is_err());
        assert_eq!(
            resolve_safe_path(root, "ML/Transformers/paper.pdf").unwrap(),
            PathBuf::from("/tmp/vault/ML/Transformers/paper.pdf")
        );
    }
}
