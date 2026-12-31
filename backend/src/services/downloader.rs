use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::StreamExt;
use lopdf::{Document, Object};
use tokio::io::AsyncWriteExt;
use url::Url;
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::services::vault::{pick_unique_stem, sanitize_file_stem};

#[derive(Debug, Default)]
pub struct PdfMeta {
    pub title: Option<String>,
    pub authors: Option<String>,
    pub page_count: Option<i64>,
}

#[derive(Debug)]
pub struct DownloadedPdf {
    pub file_stem: String,
    pub abs_path: PathBuf,
    pub file_size: i64,
    pub title: String,
    pub authors: String,
    pub page_count: Option<i64>,
    pub normalized_url: String,
}

/// Normalize a PDF URL. Supports converting arXiv /abs/ or /html/ URLs to /pdf/<id>.pdf.
pub fn normalize_pdf_url(raw: &str) -> AppResult<Url> {
    let trimmed = raw.trim();
    let mut url =
        Url::parse(trimmed).map_err(|e| AppError::BadRequest(format!("Invalid URL: {e}")))?;

    match url.scheme() {
        "http" | "https" => {}
        other => {
            return Err(AppError::BadRequest(format!(
                "Unsupported URL scheme: '{other}'"
            )))
        }
    }

    if let Some(host) = url.host_str() {
        if host.eq_ignore_ascii_case("arxiv.org") || host.eq_ignore_ascii_case("www.arxiv.org") {
            let path = url.path().to_string();
            if let Some(id) = path
                .strip_prefix("/abs/")
                .or_else(|| path.strip_prefix("/html/"))
            {
                let clean_id = id.trim_matches('/').trim_end_matches(".pdf");
                if !clean_id.is_empty() {
                    url.set_path(&format!("/pdf/{clean_id}.pdf"));
                    url.set_query(None);
                    url.set_fragment(None);
                }
            }
        }
    }

    Ok(url)
}

/// Download a PDF from `raw_url` into `dest_dir`, validate its PDF header, and extract metadata.
pub async fn download_pdf(
    raw_url: &str,
    dest_dir: &Path,
    custom_title: Option<&str>,
    custom_authors: Option<&str>,
) -> AppResult<DownloadedPdf> {
    let url = normalize_pdf_url(raw_url)?;
    tokio::fs::create_dir_all(dest_dir).await?;

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(120))
        .user_agent("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36")
        .build()
        .map_err(|e| AppError::Internal(format!("HTTP client error: {e}")))?;

    let response = client
        .get(url.clone())
        .header(
            reqwest::header::ACCEPT,
            "application/pdf,application/octet-stream;q=0.9,*/*;q=0.8",
        )
        .header(reqwest::header::ACCEPT_LANGUAGE, "en-US,en;q=0.9")
        .send()
        .await
        .map_err(|e| AppError::Download(format!("Failed to request URL: {e}")))?;

    if !response.status().is_success() {
        return Err(AppError::Download(format!(
            "Remote server returned HTTP {}",
            response.status()
        )));
    }

    let filename_from_header = response
        .headers()
        .get(reqwest::header::CONTENT_DISPOSITION)
        .and_then(|v| v.to_str().ok())
        .and_then(parse_content_disposition_filename);

    let tmp_path = dest_dir.join(format!(".offprint-dl-{}.part", Uuid::new_v4().simple()));
    let mut file = tokio::fs::File::create(&tmp_path).await?;
    let mut stream = response.bytes_stream();

    let mut header_buf: Vec<u8> = Vec::with_capacity(1024);
    let mut total_bytes: u64 = 0;

    let write_res: AppResult<()> = async {
        while let Some(chunk) = stream.next().await {
            let bytes = chunk.map_err(|e| AppError::Download(format!("Stream error: {e}")))?;
            if header_buf.len() < 1024 {
                let take = (1024 - header_buf.len()).min(bytes.len());
                header_buf.extend_from_slice(&bytes[..take]);
            }
            total_bytes += bytes.len() as u64;
            file.write_all(&bytes).await?;
        }
        file.flush().await?;
        Ok(())
    }
    .await;

    if let Err(err) = write_res {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(err);
    }
    drop(file);

    if !is_pdf_header(&header_buf) {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(AppError::Download(
            "Downloaded content is not a valid PDF file (missing %PDF- header)".into(),
        ));
    }

    let meta = extract_pdf_metadata(&tmp_path);

    let url_stem = url
        .path_segments()
        .and_then(|mut s| s.next_back())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());

    let title = custom_title
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .or_else(|| meta.title.clone().filter(|s| !s.trim().is_empty()))
        .or_else(|| {
            filename_from_header
                .as_deref()
                .map(|s| s.trim_end_matches(".pdf").to_string())
        })
        .or_else(|| {
            url_stem
                .as_deref()
                .map(|s| s.trim_end_matches(".pdf").to_string())
        })
        .unwrap_or_else(|| "Untitled Paper".to_string());

    let authors = custom_authors
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .or(meta.authors)
        .unwrap_or_default();

    let stem_seed = custom_title
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .or(filename_from_header)
        .or(meta.title)
        .or(url_stem)
        .unwrap_or_else(|| title.clone());

    let file_stem = pick_unique_stem(dest_dir, &sanitize_file_stem(&stem_seed));
    let final_path = dest_dir.join(format!("{file_stem}.pdf"));

    if let Err(err) = tokio::fs::rename(&tmp_path, &final_path).await {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(err.into());
    }

    Ok(DownloadedPdf {
        file_stem,
        abs_path: final_path,
        file_size: total_bytes as i64,
        title,
        authors,
        page_count: meta.page_count,
        normalized_url: url.to_string(),
    })
}

pub fn is_pdf_header(buf: &[u8]) -> bool {
    buf.windows(5).any(|w| w == b"%PDF-")
}

/// Persist raw uploaded PDF bytes into `dest_dir`, validate header, and extract metadata.
pub async fn save_uploaded_pdf(
    bytes: &[u8],
    original_filename: Option<&str>,
    dest_dir: &Path,
    custom_title: Option<&str>,
    custom_authors: Option<&str>,
) -> AppResult<DownloadedPdf> {
    let header_slice = &bytes[..bytes.len().min(1024)];
    if !is_pdf_header(header_slice) {
        return Err(AppError::BadRequest(
            "Uploaded file is not a valid PDF (missing %PDF- header)".into(),
        ));
    }

    tokio::fs::create_dir_all(dest_dir).await?;
    let tmp_path = dest_dir.join(format!(".offprint-up-{}.part", Uuid::new_v4().simple()));
    tokio::fs::write(&tmp_path, bytes).await?;

    let meta = extract_pdf_metadata(&tmp_path);

    let orig_stem = original_filename
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            s.trim_end_matches(".pdf")
                .trim_end_matches(".PDF")
                .to_string()
        });

    let title = custom_title
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .or_else(|| meta.title.clone().filter(|s| !s.trim().is_empty()))
        .or_else(|| orig_stem.clone())
        .unwrap_or_else(|| "Untitled Paper".to_string());

    let authors = custom_authors
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .or(meta.authors)
        .unwrap_or_default();

    let stem_seed = custom_title
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .or(orig_stem)
        .or(meta.title)
        .unwrap_or_else(|| title.clone());

    let file_stem = pick_unique_stem(dest_dir, &sanitize_file_stem(&stem_seed));
    let final_path = dest_dir.join(format!("{file_stem}.pdf"));

    if let Err(err) = tokio::fs::rename(&tmp_path, &final_path).await {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(err.into());
    }

    Ok(DownloadedPdf {
        file_stem,
        abs_path: final_path,
        file_size: bytes.len() as i64,
        title,
        authors,
        page_count: meta.page_count,
        normalized_url: String::new(),
    })
}

fn parse_content_disposition_filename(header: &str) -> Option<String> {
    for part in header.split(';') {
        let trimmed = part.trim();
        if let Some(rest) = trimmed
            .strip_prefix("filename=")
            .or_else(|| trimmed.strip_prefix("FILENAME="))
        {
            let name = rest.trim_matches('"').trim_matches('\'').trim();
            if !name.is_empty() {
                return Some(name.to_string());
            }
        }
    }
    None
}

/// Best-effort PDF metadata extraction using `lopdf`. Failures degrade gracefully.
pub fn extract_pdf_metadata(path: &Path) -> PdfMeta {
    let doc = match Document::load(path) {
        Ok(d) => d,
        Err(_) => return PdfMeta::default(),
    };

    let page_count = Some(doc.get_pages().len() as i64);
    let mut title = None;
    let mut authors = None;

    if let Ok(info_ref) = doc.trailer.get(b"Info") {
        let info_dict = match info_ref {
            Object::Reference(id) => doc.get_dictionary(*id).ok(),
            Object::Dictionary(d) => Some(d),
            _ => None,
        };

        if let Some(dict) = info_dict {
            title = dict
                .get(b"Title")
                .ok()
                .and_then(pdf_object_to_string)
                .filter(|s| !is_junk_title(s));
            authors = dict
                .get(b"Author")
                .ok()
                .and_then(pdf_object_to_string)
                .filter(|s| !is_junk_author(s));
        }
    }

    PdfMeta {
        title,
        authors,
        page_count,
    }
}

fn is_junk_title(raw: &str) -> bool {
    let s = raw.trim();
    if s.is_empty() {
        return true;
    }
    let lower = s.to_lowercase();
    if matches!(
        lower.as_str(),
        "untitled" | "document" | "paper" | "slide 1" | "presentation" | "no title"
    ) {
        return true;
    }
    if lower.starts_with("microsoft word")
        || lower.starts_with("microsoft powerpoint")
        || lower.starts_with("wps")
        || lower.ends_with(".doc")
        || lower.ends_with(".docx")
        || lower.ends_with(".pptx")
    {
        return true;
    }
    // Random hex/timestamp/UUID-like IDs (e.g. "1718947827941c58241")
    let has_whitespace = s.chars().any(char::is_whitespace);
    let all_hex_or_sep = s
        .chars()
        .all(|c| c.is_ascii_hexdigit() || c == '-' || c == '_');
    let digit_count = s.chars().filter(|c| c.is_ascii_digit()).count();
    if !has_whitespace && all_hex_or_sep && digit_count >= 6 {
        return true;
    }
    false
}

fn is_junk_author(raw: &str) -> bool {
    let lower = raw.trim().to_lowercase();
    lower.is_empty()
        || matches!(
            lower.as_str(),
            "administrator"
                | "admin"
                | "user"
                | "owner"
                | "default"
                | "unknown"
                | "lenovo"
                | "dell"
                | "hp"
                | "asus"
                | "acer"
                | "windows"
                | "macbook"
                | "pc"
        )
}

fn pdf_object_to_string(obj: &Object) -> Option<String> {
    match obj {
        Object::String(bytes, _) => {
            if bytes.starts_with(&[0xFE, 0xFF]) && bytes.len() >= 2 {
                let u16s: Vec<u16> = bytes[2..]
                    .chunks_exact(2)
                    .map(|c| u16::from_be_bytes([c[0], c[1]]))
                    .collect();
                String::from_utf16(&u16s).ok()
            } else {
                Some(String::from_utf8_lossy(bytes).trim().to_string())
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_arxiv_url() {
        let url = normalize_pdf_url("https://arxiv.org/abs/1706.03762").unwrap();
        assert_eq!(url.as_str(), "https://arxiv.org/pdf/1706.03762.pdf");

        let url2 = normalize_pdf_url("https://arxiv.org/abs/2303.08774v4").unwrap();
        assert_eq!(url2.as_str(), "https://arxiv.org/pdf/2303.08774v4.pdf");

        let direct = normalize_pdf_url("https://example.com/papers/test.pdf").unwrap();
        assert_eq!(direct.as_str(), "https://example.com/papers/test.pdf");
    }

    #[test]
    fn test_rejects_non_http_scheme() {
        assert!(normalize_pdf_url("file:///etc/passwd").is_err());
    }

    #[test]
    fn test_pdf_magic_detection() {
        assert!(is_pdf_header(b"%PDF-1.7\n..."));
        assert!(!is_pdf_header(b"<!DOCTYPE html><html>..."));
    }

    #[test]
    fn test_junk_metadata_filter() {
        assert!(is_junk_title("1718947827941c58241"));
        assert!(is_junk_title("Microsoft Word - draft.docx"));
        assert!(is_junk_title("Untitled"));
        assert!(!is_junk_title("Attention Is All You Need"));
        assert!(!is_junk_title("高频收益如何及何时可预测"));
        assert!(is_junk_author("Administrator"));
        assert!(is_junk_author("admin"));
        assert!(!is_junk_author("Ashish Vaswani"));
    }
}
