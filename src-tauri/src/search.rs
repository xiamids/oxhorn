use crate::knowledge::find_all_ci;
use crate::models::SearchHit;
use rusqlite::{params, Connection};

fn escape_like(q: &str) -> String {
    q.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
}

fn make_snippet(content: &str, query: &str) -> String {
    let flat: String = content
        .chars()
        .map(|c| if c == '\n' || c == '\r' || c == '\t' { ' ' } else { c })
        .collect();
    let start = find_all_ci(&flat, query)
        .first()
        .map(|(s, _)| *s)
        .unwrap_or(0);
    let chars: Vec<char> = flat.chars().collect();
    let byte_to_char = |b: usize| flat[..b].chars().count();
    let cpos = byte_to_char(start).min(chars.len());
    let qlen = query.chars().count();
    let from = cpos.saturating_sub(24);
    let to = (cpos + qlen + 56).min(chars.len());
    let mut s = String::new();
    if from > 0 {
        s.push('…');
    }
    s.extend(&chars[from..to]);
    if to < chars.len() {
        s.push('…');
    }
    s
}

pub fn search_chapters(conn: &Connection, query: &str, limit: usize) -> Result<Vec<SearchHit>, String> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    let limit = limit.clamp(1, 100);
    let pattern = format!("%{}%", escape_like(q));
    let mut hits: Vec<SearchHit> = Vec::new();
    let mut seen: std::collections::HashSet<i64> = std::collections::HashSet::new();

    {
        let mut stmt = conn
            .prepare(
                "SELECT c.id, c.title, c.document_id, d.title
                 FROM chapters c JOIN documents d ON d.id = c.document_id
                 WHERE c.title LIKE ?1 ESCAPE '\\'
                 ORDER BY LENGTH(c.title) ASC, c.document_id ASC, c.order_index ASC LIMIT ?2",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![pattern, limit as i64], |r| {
                Ok(SearchHit {
                    chapter_id: r.get(0)?,
                    chapter_title: r.get(1)?,
                    document_id: r.get(2)?,
                    document_title: r.get(3)?,
                    snippet: String::new(),
                    match_field: "title".to_string(),
                    score: 100.0,
                })
            })
            .map_err(|e| e.to_string())?;
        for mut hit in rows.flatten() {
            hit.snippet = format!("标题匹配：{}", hit.chapter_title);
            seen.insert(hit.chapter_id);
            hits.push(hit);
        }
    }

    {
        let mut stmt = conn
            .prepare(
                "SELECT c.id, c.title, c.document_id, d.title, c.content
                 FROM chapters c JOIN documents d ON d.id = c.document_id
                 WHERE c.content LIKE ?1 ESCAPE '\\'
                 ORDER BY c.document_id ASC, c.order_index ASC LIMIT ?2",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![pattern, limit as i64 * 2], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        for row in rows.flatten() {
            let (cid, title, did, dtitle, content) = row;
            if seen.contains(&cid) {
                continue;
            }
            let count = find_all_ci(&content, q).len();
            hits.push(SearchHit {
                chapter_id: cid,
                chapter_title: title,
                document_id: did,
                document_title: dtitle,
                snippet: make_snippet(&content, q),
                match_field: "content".to_string(),
                score: 10.0 + (count.min(20) as f64) * 0.5,
            });
            seen.insert(cid);
            if hits.len() >= limit {
                break;
            }
        }
    }

    hits.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    hits.truncate(limit);
    Ok(hits)
}
