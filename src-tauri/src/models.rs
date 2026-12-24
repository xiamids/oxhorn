use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize)]
pub struct DocumentSummary {
    pub id: i64,
    pub title: String,
    pub source_path: String,
    pub format: String,
    pub imported_at: String,
    pub chapter_count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChapterNode {
    pub id: i64,
    pub document_id: i64,
    pub parent_id: Option<i64>,
    pub title: String,
    pub level: i64,
    pub order_index: i64,
    pub status: String,
    pub has_content: bool,
    pub children: Vec<ChapterNode>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DocumentTree {
    pub document: DocumentSummary,
    pub chapters: Vec<ChapterNode>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Segment {
    pub text: String,
    pub kp_id: Option<i64>,
    pub term: Option<String>,
    pub annotated: bool,
    pub understood: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Breadcrumb {
    pub id: i64,
    pub title: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChapterDetail {
    pub id: i64,
    pub document_id: i64,
    pub parent_id: Option<i64>,
    pub title: String,
    pub level: i64,
    pub order_index: i64,
    pub status: String,
    pub content: String,
    pub locator: Option<String>,
    pub document_title: String,
    pub document_format: String,
    pub source_path: String,
    pub breadcrumbs: Vec<Breadcrumb>,
    pub segments: Vec<Segment>,
    pub paragraphs: Vec<String>,
    pub videos: Vec<ChapterVideo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KnowledgePoint {
    pub id: i64,
    pub term: String,
    pub normalized: String,
    pub source: String,
    pub understood: bool,
    pub alias_count: i64,
    pub occurrence_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Annotation {
    pub id: i64,
    pub knowledge_point_id: i64,
    pub kind: String,
    pub body: String,
    pub scope: String,
    pub document_id: Option<i64>,
    pub chapter_id: Option<i64>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChapterRef {
    pub chapter_id: i64,
    pub title: String,
    pub document_id: i64,
    pub document_title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Video {
    pub id: i64,
    pub platform: String,
    pub platform_video_id: String,
    pub title: String,
    pub author: Option<String>,
    pub duration_sec: Option<i64>,
    pub url: String,
    pub cover: Option<String>,
    pub description: Option<String>,
    pub play_count: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoCandidate {
    pub platform: String,
    pub platform_video_id: String,
    pub title: String,
    pub author: Option<String>,
    pub duration_sec: Option<i64>,
    pub url: String,
    pub cover: Option<String>,
    pub description: Option<String>,
    pub play_count: Option<i64>,
    pub score: f64,
    #[serde(default)]
    pub resolved: bool,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChapterVideo {
    pub video: Video,
    pub state: String,
    pub match_score: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct KpCard {
    pub kp: KnowledgePoint,
    pub annotations: Vec<Annotation>,
    pub related_chapters: Vec<ChapterRef>,
    pub videos: Vec<Video>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchHit {
    pub chapter_id: i64,
    pub chapter_title: String,
    pub document_id: i64,
    pub document_title: String,
    pub snippet: String,
    pub match_field: String,
    pub score: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportReport {
    pub imported: Vec<String>,
    pub chapters: i64,
    pub skipped: Vec<String>,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct VideoSearchResult {
    pub queries: Vec<String>,
    pub candidates: Vec<VideoCandidate>,
    pub provider: String,
    pub errors: Vec<String>,
}
