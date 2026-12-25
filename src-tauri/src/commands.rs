use crate::models::*;
use crate::{knowledge, library, search, videos, AppState};
use tauri::{Manager, State};


#[tauri::command]
pub fn open_devtools(window: tauri::WebviewWindow) {
    #[cfg(debug_assertions)]
    window.open_devtools();
    #[cfg(not(debug_assertions))]
    let _ = &window;
}

#[tauri::command]
pub async fn import_paths(app: tauri::AppHandle, paths: Vec<String>) -> Result<ImportReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.conn()?;
        Ok(library::import_paths(&conn, &paths))
    })
    .await
    .map_err(|e| format!("导入任务失败: {e}"))?
}

#[tauri::command]
pub fn list_documents(state: State<'_, AppState>) -> Result<Vec<DocumentSummary>, String> {
    let conn = state.conn()?;
    library::list_documents(&conn)
}

#[tauri::command]
pub fn get_trees(state: State<'_, AppState>) -> Result<Vec<DocumentTree>, String> {
    let conn = state.conn()?;
    library::get_trees(&conn)
}

#[tauri::command]
pub fn get_chapter(state: State<'_, AppState>, id: i64) -> Result<ChapterDetail, String> {
    let conn = state.conn()?;
    library::get_chapter_detail(&conn, id)
}

#[tauri::command]
pub fn rename_chapter(state: State<'_, AppState>, id: i64, title: String) -> Result<(), String> {
    let conn = state.conn()?;
    library::rename_chapter(&conn, id, &title)
}

#[tauri::command]
pub fn set_chapter_status(state: State<'_, AppState>, id: i64, status: String) -> Result<(), String> {
    let conn = state.conn()?;
    library::set_chapter_status(&conn, id, &status)
}

#[tauri::command]
pub fn merge_chapter_with_next(state: State<'_, AppState>, id: i64) -> Result<i64, String> {
    let conn = state.conn()?;
    library::merge_with_next(&conn, id)
}

#[tauri::command]
pub fn split_chapter(state: State<'_, AppState>, id: i64, paragraph_index: usize) -> Result<i64, String> {
    let conn = state.conn()?;
    library::split_chapter_at_paragraph(&conn, id, paragraph_index)
}

#[tauri::command]
pub fn delete_chapter(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let conn = state.conn()?;
    library::delete_chapter(&conn, id)
}

#[tauri::command]
pub fn delete_document(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let conn = state.conn()?;
    library::delete_document(&conn, id)
}

#[tauri::command]
pub fn delete_documents(state: State<'_, AppState>, ids: Vec<i64>) -> Result<usize, String> {
    let conn = state.conn()?;
    library::delete_documents(&conn, &ids)
}

#[tauri::command]
pub fn list_kps(state: State<'_, AppState>, query: Option<String>) -> Result<Vec<KnowledgePoint>, String> {
    let conn = state.conn()?;
    knowledge::list_kps(&conn, query.as_deref())
}

#[tauri::command]
pub fn list_chapter_kps(
    state: State<'_, AppState>,
    chapter_id: i64,
    query: Option<String>,
) -> Result<Vec<KnowledgePoint>, String> {
    let conn = state.conn()?;
    knowledge::list_chapter_kps(&conn, chapter_id, query.as_deref())
}

#[tauri::command]
pub fn create_kp_from_selection(
    state: State<'_, AppState>,
    chapter_id: i64,
    text: String,
    link_to: Option<i64>,
) -> Result<KnowledgePoint, String> {
    let conn = state.conn()?;
    knowledge::create_kp_from_selection(&conn, chapter_id, &text, link_to)
}

#[tauri::command]
pub fn get_kp_card(state: State<'_, AppState>, kp_id: i64, chapter_id: i64) -> Result<KpCard, String> {
    let conn = state.conn()?;
    knowledge::get_kp_card(&conn, kp_id, chapter_id)
}

#[tauri::command]
pub fn add_annotation(
    state: State<'_, AppState>,
    kp_id: i64,
    kind: String,
    body: String,
    scope: String,
    chapter_id: Option<i64>,
) -> Result<Annotation, String> {
    let conn = state.conn()?;
    knowledge::add_annotation(&conn, kp_id, &kind, &body, &scope, chapter_id)
}

#[tauri::command]
pub fn update_annotation(state: State<'_, AppState>, id: i64, body: String) -> Result<Annotation, String> {
    let conn = state.conn()?;
    knowledge::update_annotation(&conn, id, &body)
}

#[tauri::command]
pub fn delete_annotation(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let conn = state.conn()?;
    knowledge::delete_annotation(&conn, id)
}

#[tauri::command]
pub fn set_kp_understood(state: State<'_, AppState>, kp_id: i64, understood: bool) -> Result<KnowledgePoint, String> {
    let conn = state.conn()?;
    knowledge::set_kp_understood(&conn, kp_id, understood)
}

#[tauri::command]
pub fn search_chapters(state: State<'_, AppState>, query: String) -> Result<Vec<SearchHit>, String> {
    let conn = state.conn()?;
    search::search_chapters(&conn, &query, 40)
}

#[tauri::command]
pub async fn search_videos(
    app: tauri::AppHandle,
    chapter_id: i64,
    query: Option<String>,
) -> Result<VideoSearchResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let conn = state.conn()?;
        let client = videos::http_client();
        videos::search_videos_for_chapter(&conn, &client, chapter_id, query.as_deref())
    })
    .await
    .map_err(|e| format!("搜索任务失败: {e}"))?
}

#[tauri::command]
pub async fn resolve_video(_app: tauri::AppHandle, input: String) -> Result<VideoCandidate, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let client = videos::http_client();
        videos::resolve_video_input(&client, &input)
    })
    .await
    .map_err(|e| format!("解析任务失败: {e}"))?
}

#[tauri::command]
pub fn bind_video(state: State<'_, AppState>, chapter_id: i64, candidate: VideoCandidate) -> Result<ChapterVideo, String> {
    let conn = state.conn()?;
    videos::bind_video(&conn, chapter_id, &candidate)
}

#[tauri::command]
pub fn set_video_state(
    state: State<'_, AppState>,
    chapter_id: i64,
    video_id: i64,
    state_name: String,
) -> Result<(), String> {
    let conn = state.conn()?;
    videos::set_video_state(&conn, chapter_id, video_id, &state_name)
}

#[tauri::command]
pub fn remove_chapter_video(state: State<'_, AppState>, chapter_id: i64, video_id: i64) -> Result<(), String> {
    let conn = state.conn()?;
    videos::remove_chapter_video(&conn, chapter_id, video_id)
}
