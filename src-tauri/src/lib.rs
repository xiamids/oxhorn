pub mod commands;
pub mod db;
pub mod knowledge;
pub mod library;
pub mod models;
pub mod parser;
pub mod search;
pub mod videos;

use rusqlite::Connection;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use tauri::Manager;

pub struct AppState {
    pub db: Mutex<Connection>,
    pub db_path: PathBuf,
}

impl AppState {
    pub fn conn(&self) -> Result<MutexGuard<'_, Connection>, String> {
        self.db.lock().map_err(|_| "数据库锁异常".to_string())
    }
}

pub fn resolve_db_path(app: &tauri::AppHandle) -> PathBuf {
    if let Ok(dir) = std::env::var("OXHORN_DATA_DIR").or_else(|_| std::env::var("CHAPTERLY_DATA_DIR")) {
        if !dir.trim().is_empty() {
            return PathBuf::from(dir).join("oxhorn.db");
        }
    }
    let dir = app
        .path()
        .app_data_dir()
        .unwrap_or_else(|_| PathBuf::from("."));
    let db = dir.join("oxhorn.db");
    if !db.exists() {
        // 从旧版“章序 Chapterly”的数据目录迁移一次
        if let Some(parent) = dir.parent() {
            for legacy in [parent.join("com.chapterly.app").join("chapterly.db")] {
                if legacy.exists() && std::fs::create_dir_all(&dir).is_ok() && std::fs::copy(&legacy, &db).is_ok() {
                    break;
                }
            }
        }
    }
    db
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let db_path = resolve_db_path(&app.handle().clone());
            let conn = db::open(&db_path).map_err(|e| {
                std::io::Error::new(std::io::ErrorKind::Other, format!("无法打开数据库 {}: {e}", db_path.display()))
            })?;
            app.manage(AppState {
                db: Mutex::new(conn),
                db_path,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::open_devtools,
            commands::import_paths,
            commands::list_documents,
            commands::get_trees,
            commands::get_chapter,
            commands::rename_chapter,
            commands::set_chapter_status,
            commands::merge_chapter_with_next,
            commands::split_chapter,
            commands::delete_chapter,
            commands::delete_document,
            commands::delete_documents,
            commands::list_kps,
            commands::list_chapter_kps,
            commands::create_kp_from_selection,
            commands::get_kp_card,
            commands::add_annotation,
            commands::update_annotation,
            commands::delete_annotation,
            commands::set_kp_understood,
            commands::search_chapters,
            commands::search_videos,
            commands::resolve_video,
            commands::bind_video,
            commands::set_video_state,
            commands::remove_chapter_video,
        ])
        .run(tauri::generate_context!())
        .expect("error while running chapterly application");
}
