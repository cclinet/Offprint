use serde::{Deserialize, Serialize};
use sqlx::FromRow;

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Folder {
    pub id: String,
    pub parent_id: Option<String>,
    pub name: String,
    pub rel_path: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FolderWithCount {
    #[serde(flatten)]
    pub folder: Folder,
    pub paper_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Paper {
    pub id: String,
    pub folder_id: Option<String>,
    pub title: String,
    pub authors: String,
    pub year: Option<i64>,
    pub source_url: Option<String>,
    pub file_stem: String,
    pub pdf_rel_path: String,
    pub note_rel_path: String,
    pub file_size: i64,
    pub page_count: Option<i64>,
    pub last_read_page: i64,
    pub sort_order: i64,
    pub converted_md_rel_path: Option<String>,
    pub conversion_status: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Tag {
    pub id: String,
    pub name: String,
    pub color: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TagWithCount {
    #[serde(flatten)]
    pub tag: Tag,
    pub paper_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct PaperLink {
    pub id: String,
    pub source_paper_id: String,
    pub target_paper_id: String,
    pub relation_type: String,
    pub note: String,
    pub bidirectional: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaperLinkView {
    pub id: String,
    pub source_paper_id: String,
    pub target_paper_id: String,
    pub relation_type: String,
    pub note: String,
    pub bidirectional: bool,
    pub created_at: String,
    pub peer_paper_id: String,
    pub peer_title: String,
    pub direction: String, // "outgoing" | "incoming" | "bidirectional"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaperSummary {
    #[serde(flatten)]
    pub paper: Paper,
    pub tags: Vec<Tag>,
    pub has_note: bool,
    pub link_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaperDetail {
    #[serde(flatten)]
    pub paper: Paper,
    pub tags: Vec<Tag>,
    pub links: Vec<PaperLinkView>,
    pub has_note: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
#[allow(dead_code)]
pub struct PaperTranslation {
    pub id: String,
    pub paper_id: String,
    pub target_lang: String,
    pub format: String,
    pub output_rel_path: Option<String>,
    pub status: String,
    pub error_message: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphNode {
    pub id: String,
    pub title: String,
    pub authors: String,
    pub year: Option<i64>,
    pub folder_id: Option<String>,
    pub tags: Vec<Tag>,
    pub link_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphEdge {
    pub id: String,
    pub source: String,
    pub target: String,
    pub relation_type: String,
    pub note: String,
    pub bidirectional: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphResponse {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteResponse {
    pub paper_id: String,
    pub note_rel_path: String,
    pub content: String,
    pub exists: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncReport {
    pub folders_added: usize,
    pub papers_added: usize,
    pub papers_removed: usize,
    pub folders_removed: usize,
}
