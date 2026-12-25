use crate::db::now_ts;
use crate::knowledge;
use crate::models::*;
use crate::parser::{self, ParsedDoc};
use crate::videos;
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

fn path_key(path: &Path) -> String {
    path.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_string()
}

pub fn import_paths(conn: &Connection, paths: &[String]) -> ImportReport {
    let mut report = ImportReport {
        imported: Vec::new(),
        chapters: 0,
        skipped: Vec::new(),
        errors: Vec::new(),
    };
    for raw in paths {
        let path = PathBuf::from(raw);
        if path.is_dir() {
            import_folder(conn, &path, &mut report);
        } else if path.is_file() {
            import_single_file(conn, &path, None, &mut report);
        } else {
            report.errors.push(format!("路径不存在: {raw}"));
        }
    }
    report
}

fn import_folder(conn: &Connection, root: &Path, report: &mut ImportReport) {
    let mut files: Vec<PathBuf> = WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            !(e.depth() > 0 && (name.starts_with('.') || name == "node_modules" || name == "target"))
        })
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.into_path())
        .filter(|p| parser::is_supported(p))
        .collect();
    files.sort();
    if files.is_empty() {
        report
            .errors
            .push(format!("{} 中没有可导入的文档（支持 MD/TXT/PDF/DOCX）", root.display()));
        return;
    }
    for file in files {
        let rel = file.strip_prefix(root).unwrap_or(&file);
        let comps: Vec<String> = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy().to_string())
            .collect();
        let folder_name = if comps.len() >= 2 { Some(comps[0].as_str()) } else { None };
        import_single_file(conn, &file, folder_name, report);
    }
}

fn import_single_file(conn: &Connection, path: &Path, folder_name: Option<&str>, report: &mut ImportReport) {
    let key = path_key(path);
    let existing: Option<i64> = conn
        .query_row("SELECT id FROM documents WHERE source_path = ?1", params![key], |r| r.get(0))
        .optional()
        .unwrap_or(None);
    if existing.is_some() {
        report.skipped.push(format!("{}（已导入）", path.display()));
        return;
    }
    let parsed = match parser::parse_file(path) {
        Ok(p) => p,
        Err(e) => {
            report.errors.push(format!("{}: {e}", path.display()));
            return;
        }
    };
    match insert_document(conn, path, folder_name, &parsed) {
        Ok(chapter_count) => {
            report.imported.push(path.display().to_string());
            report.chapters += chapter_count;
        }
        Err(e) => report.errors.push(format!("{}: {e}", path.display())),
    }
}

fn insert_document(conn: &Connection, path: &Path, folder_name: Option<&str>, parsed: &ParsedDoc) -> Result<i64, String> {
    let key = path_key(path);
    let title = parsed.title.clone();
    let format = parsed.format.clone();
    let mtime = std::fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64);
    conn.execute(
        "INSERT INTO documents (title, source_path, format, imported_at, mtime) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![title, key, format, now_ts(), mtime],
    )
    .map_err(|e| format!("写入文档失败: {e}"))?;
    let doc_id = conn.last_insert_rowid();
    let mut order = 0i64;
    let mut chapters_created = 0i64;

    if parsed.plain {
        let content = parsed.sections.first().map(|s| s.content.clone()).unwrap_or_default();
        if let Some(folder) = folder_name {
            let folder_id = ensure_folder_chapter(conn, doc_id, folder, &mut order)?;
            let cid = insert_chapter(conn, doc_id, Some(folder_id), &title, 2, order, &content)?;
            chapters_created += 1;
            knowledge::extract_for_chapter(conn, cid, &content)?;
        } else {
            let cid = insert_chapter(conn, doc_id, None, &title, 1, order, &content)?;
            chapters_created += 1;
            knowledge::extract_for_chapter(conn, cid, &content)?;
        }
        return Ok(chapters_created);
    }

    let mut stack: Vec<(u32, i64)> = Vec::new();
    if let Some(folder) = folder_name {
        let folder_id = ensure_folder_chapter(conn, doc_id, folder, &mut order)?;
        let file_chapter = insert_chapter(conn, doc_id, Some(folder_id), &title, 2, order, "")?;
        order += 1;
        chapters_created += 1;
        stack.push((2, file_chapter));
    }

    for sec in &parsed.sections {
        let effective_level = if folder_name.is_some() {
            (sec.level + 2).min(6)
        } else {
            sec.level.clamp(1, 6)
        };
        while let Some((lvl, _)) = stack.last() {
            if *lvl >= effective_level {
                stack.pop();
            } else {
                break;
            }
        }
        let parent = stack.last().map(|(_, id)| *id);
        let stored_content = if parsed.format == "md" {
            parser::text::clean_markdown(&sec.content)
        } else {
            sec.content.clone()
        };
        let cid = insert_chapter(conn, doc_id, parent, &sec.title, effective_level as i64, order, &stored_content)?;
        order += 1;
        chapters_created += 1;
        if !sec.content.trim().is_empty() {
            knowledge::extract_for_chapter(conn, cid, &sec.content)?;
        }
        stack.push((effective_level, cid));
    }
    Ok(chapters_created)
}

fn ensure_folder_chapter(conn: &Connection, doc_id: i64, folder: &str, order: &mut i64) -> Result<i64, String> {
    if let Some(id) = conn
        .query_row(
            "SELECT id FROM chapters WHERE document_id = ?1 AND parent_id IS NULL AND title = ?2 AND level = 1 AND content = '' LIMIT 1",
            params![doc_id, folder],
            |r| r.get::<_, i64>(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
    {
        return Ok(id);
    }
    let id = insert_chapter(conn, doc_id, None, folder, 1, *order, "")?;
    *order += 1;
    Ok(id)
}

fn insert_chapter(
    conn: &Connection,
    doc_id: i64,
    parent_id: Option<i64>,
    title: &str,
    level: i64,
    order_index: i64,
    content: &str,
) -> Result<i64, String> {
    conn.execute(
        "INSERT INTO chapters (document_id, parent_id, title, level, order_index, content, locator, status)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, 'todo')",
        params![doc_id, parent_id, title, level, order_index, content],
    )
    .map_err(|e| format!("写入章节失败: {e}"))?;
    Ok(conn.last_insert_rowid())
}

pub fn list_documents(conn: &Connection) -> Result<Vec<DocumentSummary>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT d.id, d.title, d.source_path, d.format, d.imported_at,
                    (SELECT COUNT(*) FROM chapters c WHERE c.document_id = d.id)
             FROM documents d ORDER BY d.id ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(DocumentSummary {
                id: r.get(0)?,
                title: r.get(1)?,
                source_path: r.get(2)?,
                format: r.get(3)?,
                imported_at: r.get(4)?,
                chapter_count: r.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?;
    Ok(rows.filter_map(|r| r.ok()).collect())
}

struct ChapterRow {
    id: i64,
    document_id: i64,
    parent_id: Option<i64>,
    title: String,
    level: i64,
    order_index: i64,
    status: String,
    has_content: bool,
}

pub fn get_trees(conn: &Connection) -> Result<Vec<DocumentTree>, String> {
    let docs = list_documents(conn)?;
    let mut trees = Vec::new();
    for doc in docs {
        let mut stmt = conn
            .prepare(
                "SELECT id, document_id, parent_id, title, level, order_index, status, (content <> '')
                 FROM chapters WHERE document_id = ?1 ORDER BY order_index ASC, id ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows: Vec<ChapterRow> = stmt
            .query_map(params![doc.id], |r| {
                Ok(ChapterRow {
                    id: r.get(0)?,
                    document_id: r.get(1)?,
                    parent_id: r.get(2)?,
                    title: r.get(3)?,
                    level: r.get(4)?,
                    order_index: r.get(5)?,
                    status: r.get(6)?,
                    has_content: r.get::<_, i64>(7)? != 0,
                })
            })
            .map_err(|e| e.to_string())?
            .filter_map(|r| r.ok())
            .collect();

        let mut children_map: HashMap<Option<i64>, Vec<i64>> = HashMap::new();
        let mut row_map: HashMap<i64, ChapterRow> = HashMap::new();
        for row in rows {
            children_map.entry(row.parent_id).or_default().push(row.id);
            row_map.insert(row.id, row);
        }
        fn build(
            parent: Option<i64>,
            children_map: &HashMap<Option<i64>, Vec<i64>>,
            row_map: &HashMap<i64, ChapterRow>,
        ) -> Vec<ChapterNode> {
            let mut out = Vec::new();
            if let Some(ids) = children_map.get(&parent) {
                for id in ids {
                    if let Some(row) = row_map.get(id) {
                        out.push(ChapterNode {
                            id: row.id,
                            document_id: row.document_id,
                            parent_id: row.parent_id,
                            title: row.title.clone(),
                            level: row.level,
                            order_index: row.order_index,
                            status: row.status.clone(),
                            has_content: row.has_content,
                            children: build(Some(row.id), children_map, row_map),
                        });
                    }
                }
            }
            out
        }
        let chapters = build(None, &children_map, &row_map);
        trees.push(DocumentTree { document: doc, chapters });
    }
    Ok(trees)
}

fn chapter_breadcrumbs(conn: &Connection, chapter_id: i64, parent_id: Option<i64>) -> Result<Vec<Breadcrumb>, String> {
    let mut crumbs: Vec<Breadcrumb> = Vec::new();
    let mut cur = parent_id;
    let mut guard = 0;
    while let Some(pid) = cur {
        guard += 1;
        if guard > 100 {
            break;
        }
        let row: Option<(i64, String, Option<i64>)> = conn
            .query_row(
                "SELECT id, title, parent_id FROM chapters WHERE id = ?1",
                params![pid],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        match row {
            Some((id, title, parent)) => {
                crumbs.push(Breadcrumb { id, title });
                cur = parent;
            }
            None => break,
        }
    }
    crumbs.reverse();
    let self_title: Option<String> = conn
        .query_row("SELECT title FROM chapters WHERE id = ?1", params![chapter_id], |r| r.get(0))
        .optional()
        .map_err(|e| e.to_string())?;
    if let Some(t) = self_title {
        crumbs.push(Breadcrumb {
            id: chapter_id,
            title: t,
        });
    }
    Ok(crumbs)
}

pub fn split_paragraphs(content: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut offset = 0usize;
    for part in content.split("\n\n") {
        let start = offset;
        let end = offset + part.len();
        if !part.trim().is_empty() {
            out.push((start, end));
        }
        offset = end + 2;
    }
    out
}

pub fn get_chapter_detail(conn: &Connection, id: i64) -> Result<ChapterDetail, String> {
    let row = conn
        .query_row(
            "SELECT c.id, c.document_id, c.parent_id, c.title, c.level, c.order_index, c.status, c.content, c.locator,
                    d.title, d.format, d.source_path
             FROM chapters c JOIN documents d ON d.id = c.document_id WHERE c.id = ?1",
            params![id],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, Option<i64>>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, String>(7)?,
                    r.get::<_, Option<String>>(8)?,
                    r.get::<_, String>(9)?,
                    r.get::<_, String>(10)?,
                    r.get::<_, String>(11)?,
                ))
            },
        )
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "章节不存在".to_string())?;
    let (cid, doc_id, parent_id, title, level, order_index, status, content, locator, doc_title, doc_format, source_path) = row;
    let breadcrumbs = chapter_breadcrumbs(conn, cid, parent_id)?;
    let segments = knowledge::build_segments(conn, doc_id, cid, &content)?;
    let paragraphs = content
        .split("\n\n")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>();
    let videos = videos::list_chapter_videos(conn, cid)?;
    Ok(ChapterDetail {
        id: cid,
        document_id: doc_id,
        parent_id,
        title,
        level,
        order_index,
        status,
        content,
        locator,
        document_title: doc_title,
        document_format: doc_format,
        source_path,
        breadcrumbs,
        segments,
        paragraphs,
        videos,
    })
}

pub fn rename_chapter(conn: &Connection, id: i64, title: &str) -> Result<(), String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("章节标题不能为空".to_string());
    }
    let n = conn
        .execute("UPDATE chapters SET title = ?1 WHERE id = ?2", params![title, id])
        .map_err(|e| e.to_string())?;
    if n == 0 {
        return Err("章节不存在".to_string());
    }
    Ok(())
}

pub fn set_chapter_status(conn: &Connection, id: i64, status: &str) -> Result<(), String> {
    if !["todo", "learning", "mastered"].contains(&status) {
        return Err("未知的学习状态".to_string());
    }
    let n = conn
        .execute("UPDATE chapters SET status = ?1 WHERE id = ?2", params![status, id])
        .map_err(|e| e.to_string())?;
    if n == 0 {
        return Err("章节不存在".to_string());
    }
    Ok(())
}

pub fn merge_with_next(conn: &Connection, id: i64) -> Result<i64, String> {
    let (doc_id, parent_id, order_index, content): (i64, Option<i64>, i64, String) = conn
        .query_row(
            "SELECT document_id, parent_id, order_index, content FROM chapters WHERE id = ?1",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "章节不存在".to_string())?;

    let next: Option<(i64, String)> = conn
        .query_row(
            "SELECT id, content FROM chapters
             WHERE document_id = ?1 AND order_index > ?2
               AND ((?3 IS NULL AND parent_id IS NULL) OR parent_id = ?3)
             ORDER BY order_index ASC, id ASC LIMIT 1",
            params![doc_id, order_index, parent_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let (next_id, next_content) = next.ok_or_else(|| "没有下一章可合并".to_string())?;

    let merged = if content.trim().is_empty() {
        next_content
    } else if next_content.trim().is_empty() {
        content
    } else {
        format!("{}\n\n{}", content.trim_end(), next_content.trim_start())
    };
    conn.execute("UPDATE chapters SET content = ?1 WHERE id = ?2", params![merged, id])
        .map_err(|e| e.to_string())?;
    conn.execute("UPDATE chapters SET parent_id = ?1 WHERE parent_id = ?2", params![id, next_id])
        .map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM chapters WHERE id = ?1", params![next_id])
        .map_err(|e| e.to_string())?;
    if !merged.trim().is_empty() {
        knowledge::extract_for_chapter(conn, id, &merged)?;
    }
    Ok(id)
}

pub fn split_chapter_at_paragraph(conn: &Connection, id: i64, paragraph_index: usize) -> Result<i64, String> {
    let (doc_id, parent_id, title, level, order_index, content): (i64, Option<i64>, String, i64, i64, String) = conn
        .query_row(
            "SELECT document_id, parent_id, title, level, order_index, content FROM chapters WHERE id = ?1",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "章节不存在".to_string())?;
    let paras = split_paragraphs(&content);
    if paragraph_index == 0 || paragraph_index >= paras.len() {
        return Err("请选择有效的拆分位置（不能在开头或超出内容）".to_string());
    }
    let split_at = paras[paragraph_index].0;
    let left = content[..split_at].trim_end().to_string();
    let right = content[split_at..].trim_start().to_string();
    if left.is_empty() || right.is_empty() {
        return Err("拆分后存在空章节".to_string());
    }
    conn.execute(
        "UPDATE chapters SET order_index = order_index + 1
         WHERE document_id = ?1 AND order_index > ?2
           AND ((?3 IS NULL AND parent_id IS NULL) OR parent_id = ?3)",
        params![doc_id, order_index, parent_id],
    )
    .map_err(|e| e.to_string())?;
    conn.execute("UPDATE chapters SET content = ?1 WHERE id = ?2", params![left, id])
        .map_err(|e| e.to_string())?;
    let new_title = format!("{}（续）", title);
    let new_id = insert_chapter(conn, doc_id, parent_id, &new_title, level, order_index + 1, &right)?;
    knowledge::extract_for_chapter(conn, new_id, &right)?;
    Ok(new_id)
}

pub fn delete_chapter(conn: &Connection, id: i64) -> Result<(), String> {
    conn.execute("DELETE FROM chapters WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn delete_document(conn: &Connection, id: i64) -> Result<(), String> {
    conn.execute("DELETE FROM documents WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// 批量移除文档（一个事务内完成），返回实际删除的数量
pub fn delete_documents(conn: &Connection, ids: &[i64]) -> Result<usize, String> {
    if ids.is_empty() {
        return Ok(0);
    }
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    let mut removed = 0usize;
    for id in ids {
        removed += tx
            .execute("DELETE FROM documents WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(removed)
}

/// 测试与调试辅助：解析文件后直接导入库
#[allow(dead_code)]
pub fn import_for_test(conn: &Connection, path: &Path) -> ImportReport {
    import_paths(conn, &[path.to_string_lossy().to_string()])
}
