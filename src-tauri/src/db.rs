use rusqlite::{Connection, Result as SqlResult};
use std::path::Path;

pub fn now_ts() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

pub fn open(path: &Path) -> SqlResult<Connection> {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let conn = Connection::open(path)?;
    init(&conn)?;
    Ok(conn)
}

pub fn open_in_memory() -> SqlResult<Connection> {
    let conn = Connection::open_in_memory()?;
    init(&conn)?;
    Ok(conn)
}

pub fn init(conn: &Connection) -> SqlResult<()> {
    conn.execute_batch(
        r#"
        PRAGMA foreign_keys = ON;
        PRAGMA journal_mode = WAL;

        CREATE TABLE IF NOT EXISTS documents (
          id INTEGER PRIMARY KEY,
          title TEXT NOT NULL,
          source_path TEXT NOT NULL,
          format TEXT NOT NULL,
          imported_at TEXT NOT NULL,
          mtime INTEGER
        );

        CREATE TABLE IF NOT EXISTS chapters (
          id INTEGER PRIMARY KEY,
          document_id INTEGER NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
          parent_id INTEGER REFERENCES chapters(id) ON DELETE CASCADE,
          title TEXT NOT NULL,
          level INTEGER NOT NULL,
          order_index INTEGER NOT NULL,
          content TEXT NOT NULL DEFAULT '',
          locator TEXT,
          status TEXT NOT NULL DEFAULT 'todo'
        );
        CREATE INDEX IF NOT EXISTS idx_chapters_doc ON chapters(document_id, order_index);
        CREATE INDEX IF NOT EXISTS idx_chapters_parent ON chapters(parent_id);

        CREATE TABLE IF NOT EXISTS knowledge_points (
          id INTEGER PRIMARY KEY,
          term TEXT NOT NULL,
          normalized TEXT NOT NULL UNIQUE,
          source TEXT NOT NULL DEFAULT 'manual',
          understood INTEGER NOT NULL DEFAULT 0,
          created_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS kp_aliases (
          id INTEGER PRIMARY KEY,
          knowledge_point_id INTEGER NOT NULL REFERENCES knowledge_points(id) ON DELETE CASCADE,
          alias TEXT NOT NULL,
          normalized TEXT NOT NULL UNIQUE
        );

        CREATE TABLE IF NOT EXISTS knowledge_point_occurrences (
          id INTEGER PRIMARY KEY,
          knowledge_point_id INTEGER NOT NULL REFERENCES knowledge_points(id) ON DELETE CASCADE,
          chapter_id INTEGER NOT NULL REFERENCES chapters(id) ON DELETE CASCADE,
          locator TEXT NOT NULL DEFAULT '',
          surface_text TEXT NOT NULL,
          UNIQUE(knowledge_point_id, chapter_id, locator)
        );

        CREATE TABLE IF NOT EXISTS annotations (
          id INTEGER PRIMARY KEY,
          knowledge_point_id INTEGER NOT NULL REFERENCES knowledge_points(id) ON DELETE CASCADE,
          kind TEXT NOT NULL DEFAULT 'explain',
          body TEXT NOT NULL,
          scope TEXT NOT NULL DEFAULT 'global',
          document_id INTEGER REFERENCES documents(id) ON DELETE CASCADE,
          chapter_id INTEGER REFERENCES chapters(id) ON DELETE CASCADE,
          created_at TEXT NOT NULL,
          updated_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_annotations_kp ON annotations(knowledge_point_id);

        CREATE TABLE IF NOT EXISTS videos (
          id INTEGER PRIMARY KEY,
          platform TEXT NOT NULL,
          platform_video_id TEXT NOT NULL,
          title TEXT NOT NULL,
          author TEXT,
          duration_sec INTEGER,
          url TEXT NOT NULL,
          cover TEXT,
          description TEXT,
          play_count INTEGER,
          metadata_json TEXT,
          created_at TEXT NOT NULL,
          UNIQUE(platform, platform_video_id)
        );

        CREATE TABLE IF NOT EXISTS chapter_videos (
          chapter_id INTEGER NOT NULL REFERENCES chapters(id) ON DELETE CASCADE,
          video_id INTEGER NOT NULL REFERENCES videos(id) ON DELETE CASCADE,
          match_score REAL NOT NULL DEFAULT 0,
          state TEXT NOT NULL DEFAULT 'candidate',
          created_at TEXT NOT NULL,
          PRIMARY KEY (chapter_id, video_id)
        );

        CREATE TABLE IF NOT EXISTS notes (
          id INTEGER PRIMARY KEY,
          video_id INTEGER REFERENCES videos(id) ON DELETE CASCADE,
          chapter_id INTEGER REFERENCES chapters(id) ON DELETE CASCADE,
          timestamp_sec INTEGER,
          body TEXT NOT NULL,
          created_at TEXT NOT NULL
        );
        "#,
    )?;
    Ok(())
}
