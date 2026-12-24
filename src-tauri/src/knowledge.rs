use crate::db::now_ts;
use crate::models::*;
use regex::Regex;
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::HashSet;
use std::sync::LazyLock;

static RE_BACKTICK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"`([^`\n]{2,30})`").unwrap());
static RE_BOLD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\*\*([^*\n]{2,30})\*\*").unwrap());
static RE_QUOTE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"["“「『《]([^"”」』》\n]{2,30})["”」』》]"#).unwrap());
static RE_EN_TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Za-z][A-Za-z0-9_+#.\-]{1,28}").unwrap());

const GLOSSARY: &[&str] = &[
    "所有权", "借用", "生命周期", "闭包", "迭代器", "泛型", "模式匹配", "错误处理", "并发", "异步",
    "协程", "线程", "进程", "死锁", "竞态条件", "互斥锁", "原子操作", "哈希表", "二叉树", "红黑树",
    "B+树", "动态规划", "贪心算法", "递归", "回溯", "分治", "排序算法", "时间复杂度", "空间复杂度",
    "指针", "引用", "栈", "堆", "队列", "链表", "数组", "索引", "事务", "范式", "主键", "外键",
    "缓存", "消息队列", "负载均衡", "分布式", "微服务", "一致性哈希", "布隆过滤器", "函数式编程",
    "面向对象", "多态", "继承", "封装", "设计模式", "单例模式", "观察者模式", "工厂模式",
    "虚拟DOM", "响应式", "组件化", "编译器", "解释器", "链接器", "内存安全", "垃圾回收", "RAII",
    "宏", "模块化", "包管理", "单元测试", "集成测试", "持续集成", "容器", "虚拟化", "操作系统",
    "文件系统", "页表", "系统调用", "中间件", "序列化", "反序列化", "依赖注入", "状态机", "正则表达式",
    "Rust", "Tauri", "SQLite", "Tokio", "Reqwest", "Serde", "React", "TypeScript", "JavaScript",
    "Python", "Linux", "Windows", "Docker", "Kubernetes", "Git", "API", "SDK", "CLI", "JSON", "YAML",
    "HTML", "CSS", "SQL", "HTTP", "HTTPS", "TCP", "UDP", "DNS", "TLS", "SSL", "JWT", "OAuth", "REST",
    "GraphQL", "WebSocket", "npm", "Cargo", "WASM", "WebView", "MVVM", "FFI", "ABI",
];

const STOPWORDS: &[&str] = &[
    "the", "and", "for", "with", "this", "that", "from", "are", "was", "not", "you", "your", "can",
    "will", "have", "has", "but", "all", "one", "two", "use", "using", "into", "when", "then", "than",
    "its", "they", "them", "their", "there", "here", "what", "which", "who", "how", "why", "where",
    "also", "more", "most", "some", "any", "each", "other", "only", "just", "like", "make", "made",
    "does", "did", "done", "been", "being", "were", "would", "should", "could", "about", "after",
    "before", "between", "over", "under", "such", "very", "much", "many", "may", "might", "must",
    "need", "way", "ways", "new", "old", "first", "second", "last", "next", "well", "good", "best",
    "better", "example", "note", "tips", "todo", "etc", "via", "per", "out", "off", "up", "down", "on",
    "in", "to", "of", "an", "is", "be", "as", "by", "or", "if", "at", "do", "no", "so", "we", "he",
    "she", "it", "my", "me", "us", "am", "are", "his", "her", "our", "yes", "key", "value", "type",
];

/// 归一化知识点名称：去首尾标点、压缩空白、转小写
pub fn normalize(term: &str) -> String {
    let trimmed = term.trim().trim_matches(|c: char| {
        c.is_whitespace()
            || "“”\"'‘’「」『』《》【】()（）[]{}.,;:!?。，；：！？、～~`*".contains(c)
    });
    trimmed
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

pub fn is_valid_term(term: &str) -> bool {
    let n = normalize(term);
    let count = n.chars().count();
    if !(2..=40).contains(&count) {
        return false;
    }
    n.chars().any(|c| c.is_alphabetic() || ('\u{4e00}'..='\u{9fff}').contains(&c))
}

fn chars_eq_ci(a: char, b: char) -> bool {
    a == b || (a.is_ascii() && b.is_ascii() && a.eq_ignore_ascii_case(&b))
}

/// 不区分 ASCII 大小写地查找全部出现位置（非重叠），返回字节区间
pub fn find_all_ci(hay: &str, needle: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    if needle.is_empty() || hay.is_empty() {
        return out;
    }
    if needle.is_ascii() {
        let hb = hay.as_bytes();
        let nb = needle.as_bytes();
        let n = nb.len();
        if hb.len() < n {
            return out;
        }
        let mut i = 0usize;
        while i + n <= hb.len() {
            if hb[i..i + n].eq_ignore_ascii_case(nb) {
                out.push((i, i + n));
                i += n;
            } else {
                i += 1;
            }
        }
        return out;
    }
    if !needle.chars().any(|c| c.is_ascii_alphabetic()) {
        for (i, _) in hay.match_indices(needle) {
            out.push((i, i + needle.len()));
        }
        return out;
    }
    // 混合大小写/CJK：逐字符比较
    let starts: Vec<usize> = hay.char_indices().map(|(i, _)| i).collect();
    let needle_chars: Vec<char> = needle.chars().collect();
    let mut idx = 0;
    while idx < starts.len() {
        let start = starts[idx];
        let mut hit = true;
        let mut end = start;
        let mut hchars = hay[start..].chars();
        for &nc in &needle_chars {
            match hchars.next() {
                Some(hc) if chars_eq_ci(hc, nc) => end += hc.len_utf8(),
                _ => {
                    hit = false;
                    break;
                }
            }
        }
        if hit {
            out.push((start, end));
            // 跳到匹配之后
            while idx < starts.len() && starts[idx] < end {
                idx += 1;
            }
        } else {
            idx += 1;
        }
    }
    out
}

pub fn find_first_ci(hay: &str, needle: &str) -> Option<(usize, usize)> {
    find_all_ci(hay, needle).into_iter().next()
}

fn is_tech_token(tok: &str, allow_plain_capital: bool) -> bool {
    let lower = tok.to_lowercase();
    if STOPWORDS.contains(&lower.as_str()) {
        return false;
    }
    if tok.chars().count() < 2 {
        return false;
    }
    let has_inner_upper = tok.chars().skip(1).any(|c| c.is_ascii_uppercase());
    let has_symbol = tok.contains('+') || tok.contains('#') || tok.contains('_') || tok.contains('.');
    let known = GLOSSARY.iter().any(|g| g.eq_ignore_ascii_case(tok));
    let looks_acronym = tok.chars().filter(|c| c.is_ascii_uppercase()).count() >= 2;
    let starts_upper = tok.chars().next().map(|c| c.is_ascii_uppercase()).unwrap_or(false) && tok.chars().count() >= 3;
    known || has_inner_upper || has_symbol || looks_acronym || (allow_plain_capital && starts_upper)
}

/// 从章节正文中按本地规则抽取候选知识点，返回 (表面文本, 首次出现字节偏移)
pub fn extract_candidates(content: &str) -> Vec<(String, usize)> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<(String, usize)> = Vec::new();
    let push = |term: &str, pos: usize, out: &mut Vec<(String, usize)>, seen: &mut HashSet<String>| {
        if !is_valid_term(term) {
            return;
        }
        let n = normalize(term);
        if seen.insert(n) {
            out.push((term.trim().to_string(), pos));
        }
    };

    for caps in RE_BACKTICK.captures_iter(content) {
        if let Some(m) = caps.get(1) {
            push(m.as_str(), m.start(), &mut out, &mut seen);
        }
    }
    for caps in RE_BOLD.captures_iter(content) {
        if let Some(m) = caps.get(1) {
            push(m.as_str(), m.start(), &mut out, &mut seen);
        }
    }
    for caps in RE_QUOTE.captures_iter(content) {
        if let Some(m) = caps.get(1) {
            push(m.as_str(), m.start(), &mut out, &mut seen);
        }
    }
    for g in GLOSSARY {
        if let Some((s, e)) = find_first_ci(content, g) {
            push(&content[s..e], s, &mut out, &mut seen);
        }
    }
    // 纯英文正文里“首字母大写的普通单词”不算技术词，免得满屏高亮；中英混排时仍保留
    let has_cjk = content.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c));
    for m in RE_EN_TOKEN.find_iter(content) {
        let tok = m.as_str().trim_end_matches(['.', '-']);
        if tok.len() >= 2 && is_tech_token(tok, has_cjk) {
            push(tok, m.start(), &mut out, &mut seen);
        }
    }
    out.truncate(24);
    out
}

pub fn ensure_kp(conn: &Connection, term: &str, source: &str) -> Result<i64, String> {
    let display = term.trim();
    let normalized = normalize(display);
    if !is_valid_term(display) {
        return Err("知识点名称需为 2-40 个字符，且包含文字".to_string());
    }
    if let Some(id) = conn
        .query_row(
            "SELECT id FROM knowledge_points WHERE normalized = ?1",
            params![normalized],
            |r| r.get::<_, i64>(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
    {
        return Ok(id);
    }
    conn.execute(
        "INSERT INTO knowledge_points (term, normalized, source, understood, created_at) VALUES (?1, ?2, ?3, 0, ?4)",
        params![display, normalized, source, now_ts()],
    )
    .map_err(|e| e.to_string())?;
    Ok(conn.last_insert_rowid())
}

fn insert_occurrence(conn: &Connection, kp_id: i64, chapter_id: i64, content: &str, term: &str) -> Result<bool, String> {
    if let Some((s, e)) = find_first_ci(content, term) {
        let locator = format!("offset:{s}");
        conn.execute(
            "INSERT OR IGNORE INTO knowledge_point_occurrences (knowledge_point_id, chapter_id, locator, surface_text) VALUES (?1, ?2, ?3, ?4)",
            params![kp_id, chapter_id, locator, &content[s..e]],
        )
        .map_err(|e| e.to_string())?;
        Ok(true)
    } else {
        Ok(false)
    }
}

/// 为一个知识点在所有章节中补全出现记录（跨文档共享的基础）
pub fn backfill_occurrences(conn: &Connection, kp_id: i64, terms: &[String]) -> Result<usize, String> {
    let mut stmt = conn
        .prepare("SELECT id, content FROM chapters WHERE content <> ''")
        .map_err(|e| e.to_string())?;
    let rows: Vec<(i64, String)> = stmt
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();
    let mut created = 0;
    for (cid, content) in rows {
        for term in terms {
            if insert_occurrence(conn, kp_id, cid, &content, term)? {
                created += 1;
                break;
            }
        }
    }
    Ok(created)
}

/// 导入章节时调用：抽取候选知识点并写入知识点/出现表
pub fn extract_for_chapter(conn: &Connection, chapter_id: i64, content: &str) -> Result<usize, String> {
    let candidates = extract_candidates(content);
    let mut count = 0;
    for (term, _pos) in candidates {
        let kp_id = ensure_kp(conn, &term, "auto")?;
        if insert_occurrence(conn, kp_id, chapter_id, content, &term)? {
            count += 1;
        }
    }
    Ok(count)
}

struct TermEntry {
    surface: String,
    kp_id: i64,
    understood: bool,
    annotated: bool,
}

fn visible_annotation_kps(conn: &Connection, document_id: i64, chapter_id: i64) -> Result<HashSet<i64>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT DISTINCT knowledge_point_id FROM annotations
             WHERE scope = 'global'
                OR (scope = 'document' AND document_id = ?1)
                OR (scope = 'chapter' AND chapter_id = ?2)",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![document_id, chapter_id], |r| r.get::<_, i64>(0))
        .map_err(|e| e.to_string())?;
    Ok(rows.filter_map(|r| r.ok()).collect())
}

fn load_terms(conn: &Connection, document_id: i64, chapter_id: i64) -> Result<Vec<TermEntry>, String> {
    let annotated = visible_annotation_kps(conn, document_id, chapter_id)?;
    let mut entries: Vec<TermEntry> = Vec::new();
    {
        let mut stmt = conn
            .prepare("SELECT id, term, understood FROM knowledge_points")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?))
            })
            .map_err(|e| e.to_string())?;
        for row in rows.flatten() {
            entries.push(TermEntry {
                surface: row.1,
                kp_id: row.0,
                understood: row.2 != 0,
                annotated: annotated.contains(&row.0),
            });
        }
    }
    {
        let mut stmt = conn
            .prepare("SELECT knowledge_point_id, alias FROM kp_aliases")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
            .map_err(|e| e.to_string())?;
        for row in rows.flatten() {
            entries.push(TermEntry {
                surface: row.1,
                kp_id: row.0,
                understood: annotated.contains(&row.0),
                annotated: annotated.contains(&row.0),
            });
        }
    }
    entries.retain(|e| e.surface.chars().count() >= 2);
    entries.sort_by(|a, b| b.surface.chars().count().cmp(&a.surface.chars().count()));
    Ok(entries)
}

/// 把章节正文切成带高亮标记的片段
pub fn build_segments(
    conn: &Connection,
    document_id: i64,
    chapter_id: i64,
    content: &str,
) -> Result<Vec<Segment>, String> {
    if content.is_empty() {
        return Ok(Vec::new());
    }
    let terms = load_terms(conn, document_id, chapter_id)?;
    let mut intervals: Vec<(usize, usize, i64, String, bool, bool)> = Vec::new();
    for t in &terms {
        for (s, e) in find_all_ci(content, &t.surface) {
            if intervals.iter().any(|(is, ie, ..)| s < *ie && *is < e) {
                continue;
            }
            intervals.push((s, e, t.kp_id, t.surface.clone(), t.annotated, t.understood));
        }
    }
    intervals.sort_by_key(|x| x.0);
    let mut segments: Vec<Segment> = Vec::new();
    let mut cursor = 0usize;
    for (s, e, kp_id, term, annotated, understood) in intervals {
        if s > cursor {
            segments.push(Segment {
                text: content[cursor..s].to_string(),
                kp_id: None,
                term: None,
                annotated: false,
                understood: false,
            });
        }
        segments.push(Segment {
            text: content[s..e].to_string(),
            kp_id: Some(kp_id),
            term: Some(term),
            annotated,
            understood,
        });
        cursor = e;
    }
    if cursor < content.len() {
        segments.push(Segment {
            text: content[cursor..].to_string(),
            kp_id: None,
            term: None,
            annotated: false,
            understood: false,
        });
    }
    Ok(segments)
}

pub fn get_kp(conn: &Connection, kp_id: i64) -> Result<KnowledgePoint, String> {
    conn.query_row(
        "SELECT k.id, k.term, k.normalized, k.source, k.understood,
                (SELECT COUNT(*) FROM kp_aliases a WHERE a.knowledge_point_id = k.id),
                (SELECT COUNT(*) FROM knowledge_point_occurrences o WHERE o.knowledge_point_id = k.id)
         FROM knowledge_points k WHERE k.id = ?1",
        params![kp_id],
        |r| {
            Ok(KnowledgePoint {
                id: r.get(0)?,
                term: r.get(1)?,
                normalized: r.get(2)?,
                source: r.get(3)?,
                understood: r.get::<_, i64>(4)? != 0,
                alias_count: r.get(5)?,
                occurrence_count: r.get(6)?,
            })
        },
    )
    .map_err(|_| "知识点不存在".to_string())
}

pub fn list_kps(conn: &Connection, query: Option<&str>) -> Result<Vec<KnowledgePoint>, String> {
    let q = query.unwrap_or("").trim().to_lowercase();
    let mut stmt = conn
        .prepare(
            "SELECT k.id, k.term, k.normalized, k.source, k.understood,
                    (SELECT COUNT(*) FROM kp_aliases a WHERE a.knowledge_point_id = k.id),
                    (SELECT COUNT(*) FROM knowledge_point_occurrences o WHERE o.knowledge_point_id = k.id) AS occ
             FROM knowledge_points k
             WHERE (?1 = '' OR k.normalized LIKE ?2 OR EXISTS (SELECT 1 FROM kp_aliases a WHERE a.knowledge_point_id = k.id AND a.normalized LIKE ?2))
             ORDER BY occ DESC, k.id ASC LIMIT 300",
        )
        .map_err(|e| e.to_string())?;
    let pattern = format!("%{q}%");
    let rows = stmt
        .query_map(params![q, pattern], |r| {
            Ok(KnowledgePoint {
                id: r.get(0)?,
                term: r.get(1)?,
                normalized: r.get(2)?,
                source: r.get(3)?,
                understood: r.get::<_, i64>(4)? != 0,
                alias_count: r.get(5)?,
                occurrence_count: r.get(6)?,
            })
        })
        .map_err(|e| e.to_string())?;
    Ok(rows.filter_map(|r| r.ok()).collect())
}

/// 只列出某个章节正文里出现的知识点
pub fn list_chapter_kps(conn: &Connection, chapter_id: i64, query: Option<&str>) -> Result<Vec<KnowledgePoint>, String> {
    let q = query.unwrap_or("").trim().to_lowercase();
    let mut stmt = conn
        .prepare(
            "SELECT k.id, k.term, k.normalized, k.source, k.understood,
                    (SELECT COUNT(*) FROM kp_aliases a WHERE a.knowledge_point_id = k.id),
                    (SELECT COUNT(*) FROM knowledge_point_occurrences o2 WHERE o2.knowledge_point_id = k.id) AS occ,
                    (SELECT COUNT(*) FROM knowledge_point_occurrences o3 WHERE o3.knowledge_point_id = k.id AND o3.chapter_id = ?1) AS occ_chapter
             FROM knowledge_points k
             WHERE EXISTS (SELECT 1 FROM knowledge_point_occurrences o WHERE o.knowledge_point_id = k.id AND o.chapter_id = ?1)
               AND (?2 = '' OR k.normalized LIKE ?3 OR EXISTS (SELECT 1 FROM kp_aliases a WHERE a.knowledge_point_id = k.id AND a.normalized LIKE ?3))
             ORDER BY occ_chapter DESC, occ DESC, k.id ASC LIMIT 300",
        )
        .map_err(|e| e.to_string())?;
    let pattern = format!("%{q}%");
    let rows = stmt
        .query_map(params![chapter_id, q, pattern], |r| {
            Ok(KnowledgePoint {
                id: r.get(0)?,
                term: r.get(1)?,
                normalized: r.get(2)?,
                source: r.get(3)?,
                understood: r.get::<_, i64>(4)? != 0,
                alias_count: r.get(5)?,
                occurrence_count: r.get(6)?,
            })
        })
        .map_err(|e| e.to_string())?;
    Ok(rows.filter_map(|r| r.ok()).collect())
}

fn row_to_annotation(r: &rusqlite::Row) -> rusqlite::Result<Annotation> {
    Ok(Annotation {
        id: r.get(0)?,
        knowledge_point_id: r.get(1)?,
        kind: r.get(2)?,
        body: r.get(3)?,
        scope: r.get(4)?,
        document_id: r.get(5)?,
        chapter_id: r.get(6)?,
        created_at: r.get(7)?,
        updated_at: r.get(8)?,
    })
}

const KIND_ORDER: &[&str] = &["explain", "example", "pitfall"];

pub fn get_kp_card(conn: &Connection, kp_id: i64, chapter_id: i64) -> Result<KpCard, String> {
    let kp = get_kp(conn, kp_id)?;
    let document_id: i64 = conn
        .query_row("SELECT document_id FROM chapters WHERE id = ?1", params![chapter_id], |r| r.get(0))
        .map_err(|_| "章节不存在".to_string())?;

    let mut annotations: Vec<Annotation> = {
        let mut stmt = conn
            .prepare(
                "SELECT id, knowledge_point_id, kind, body, scope, document_id, chapter_id, created_at, updated_at
                 FROM annotations
                 WHERE knowledge_point_id = ?1
                   AND (scope = 'global' OR (scope = 'document' AND document_id = ?2) OR (scope = 'chapter' AND chapter_id = ?3))
                 ORDER BY id ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![kp_id, document_id, chapter_id], row_to_annotation)
            .map_err(|e| e.to_string())?;
        rows.filter_map(|r| r.ok()).collect()
    };
    annotations.sort_by_key(|a| {
        (
            KIND_ORDER.iter().position(|k| *k == a.kind).unwrap_or(9),
            a.id,
        )
    });

    let related_chapters: Vec<ChapterRef> = {
        let mut stmt = conn
            .prepare(
                "SELECT c.id, c.title, c.document_id, d.title
                 FROM knowledge_point_occurrences o
                 JOIN chapters c ON c.id = o.chapter_id
                 JOIN documents d ON d.id = c.document_id
                 WHERE o.knowledge_point_id = ?1
                 ORDER BY c.document_id ASC, c.order_index ASC LIMIT 12",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![kp_id], |r| {
                Ok(ChapterRef {
                    chapter_id: r.get(0)?,
                    title: r.get(1)?,
                    document_id: r.get(2)?,
                    document_title: r.get(3)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.filter_map(|r| r.ok()).collect()
    };

    let videos: Vec<Video> = {
        let mut stmt = conn
            .prepare(
                "SELECT DISTINCT v.id, v.platform, v.platform_video_id, v.title, v.author, v.duration_sec, v.url, v.cover, v.description, v.play_count
                 FROM videos v
                 JOIN chapter_videos cv ON cv.video_id = v.id AND cv.state = 'bound'
                 JOIN knowledge_point_occurrences o ON o.chapter_id = cv.chapter_id
                 WHERE o.knowledge_point_id = ?1
                 ORDER BY v.id ASC LIMIT 6",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![kp_id], |r| {
                Ok(Video {
                    id: r.get(0)?,
                    platform: r.get(1)?,
                    platform_video_id: r.get(2)?,
                    title: r.get(3)?,
                    author: r.get(4)?,
                    duration_sec: r.get(5)?,
                    url: r.get(6)?,
                    cover: r.get(7)?,
                    description: r.get(8)?,
                    play_count: r.get(9)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.filter_map(|r| r.ok()).collect()
    };

    Ok(KpCard {
        kp,
        annotations,
        related_chapters,
        videos,
    })
}

pub fn add_annotation(
    conn: &Connection,
    kp_id: i64,
    kind: &str,
    body: &str,
    scope: &str,
    chapter_id: Option<i64>,
) -> Result<Annotation, String> {
    let body = body.trim();
    if body.is_empty() {
        return Err("标注内容不能为空".to_string());
    }
    if kp_id <= 0 {
        return Err("知识点不存在".to_string());
    }
    let kind = if KIND_ORDER.contains(&kind) { kind } else { "explain" };
    let scope = match scope {
        "document" | "chapter" => scope,
        _ => "global",
    };
    let mut document_id: Option<i64> = None;
    let mut chapter_ref: Option<i64> = None;
    if let Some(cid) = chapter_id {
        let did: i64 = conn
            .query_row("SELECT document_id FROM chapters WHERE id = ?1", params![cid], |r| r.get(0))
            .map_err(|_| "章节不存在".to_string())?;
        match scope {
            "document" => document_id = Some(did),
            "chapter" => chapter_ref = Some(cid),
            _ => {}
        }
    } else if scope != "global" {
        return Err("文档/章节范围的标注需要提供章节".to_string());
    }
    let now = now_ts();
    conn.execute(
        "INSERT INTO annotations (knowledge_point_id, kind, body, scope, document_id, chapter_id, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
        params![kp_id, kind, body, scope, document_id, chapter_ref, now],
    )
    .map_err(|e| format!("保存标注失败: {e}"))?;
    let id = conn.last_insert_rowid();
    conn.query_row(
        "SELECT id, knowledge_point_id, kind, body, scope, document_id, chapter_id, created_at, updated_at FROM annotations WHERE id = ?1",
        params![id],
        row_to_annotation,
    )
    .map_err(|e| e.to_string())
}

pub fn update_annotation(conn: &Connection, id: i64, body: &str) -> Result<Annotation, String> {
    let body = body.trim();
    if body.is_empty() {
        return Err("标注内容不能为空".to_string());
    }
    let n = conn
        .execute(
            "UPDATE annotations SET body = ?1, updated_at = ?2 WHERE id = ?3",
            params![body, now_ts(), id],
        )
        .map_err(|e| e.to_string())?;
    if n == 0 {
        return Err("标注不存在".to_string());
    }
    conn.query_row(
        "SELECT id, knowledge_point_id, kind, body, scope, document_id, chapter_id, created_at, updated_at FROM annotations WHERE id = ?1",
        params![id],
        row_to_annotation,
    )
    .map_err(|e| e.to_string())
}

pub fn delete_annotation(conn: &Connection, id: i64) -> Result<(), String> {
    conn.execute("DELETE FROM annotations WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn set_kp_understood(conn: &Connection, kp_id: i64, understood: bool) -> Result<KnowledgePoint, String> {
    conn.execute(
        "UPDATE knowledge_points SET understood = ?1 WHERE id = ?2",
        params![if understood { 1 } else { 0 }, kp_id],
    )
    .map_err(|e| e.to_string())?;
    get_kp(conn, kp_id)
}

/// 手动把选中文本创建为知识点（或关联到已有知识点作为别名）
pub fn create_kp_from_selection(
    conn: &Connection,
    chapter_id: i64,
    text: &str,
    link_to: Option<i64>,
) -> Result<KnowledgePoint, String> {
    let display = text.trim();
    let normalized = normalize(display);
    if !is_valid_term(display) {
        return Err("选中的文本需为 2-40 个字符".to_string());
    }
    let content: String = conn
        .query_row("SELECT content FROM chapters WHERE id = ?1", params![chapter_id], |r| r.get(0))
        .map_err(|_| "章节不存在".to_string())?;

    let kp_id = if let Some(existing) = link_to {
        let kp_norm: String = conn
            .query_row("SELECT normalized FROM knowledge_points WHERE id = ?1", params![existing], |r| r.get(0))
            .map_err(|_| "目标知识点不存在".to_string())?;
        if kp_norm != normalized {
            let taken: Option<i64> = conn
                .query_row(
                    "SELECT knowledge_point_id FROM kp_aliases WHERE normalized = ?1
                     UNION SELECT id FROM knowledge_points WHERE normalized = ?1 LIMIT 1",
                    params![normalized],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            if let Some(other) = taken {
                if other != existing {
                    return Err("该名称已属于其他知识点".to_string());
                }
            } else {
                conn.execute(
                    "INSERT INTO kp_aliases (knowledge_point_id, alias, normalized) VALUES (?1, ?2, ?3)",
                    params![existing, display, normalized],
                )
                .map_err(|e| format!("别名保存失败: {e}"))?;
            }
        }
        existing
    } else {
        ensure_kp(conn, display, "manual")?
    };

    insert_occurrence(conn, kp_id, chapter_id, &content, display)?;
    let alias_terms: Vec<String> = {
        let mut v = vec![display.to_string()];
        let mut stmt = conn
            .prepare("SELECT alias FROM kp_aliases WHERE knowledge_point_id = ?1")
            .map_err(|e| e.to_string())?;
        let rows = stmt.query_map(params![kp_id], |r| r.get::<_, String>(0)).map_err(|e| e.to_string())?;
        for r in rows.flatten() {
            v.push(r);
        }
        v
    };
    backfill_occurrences(conn, kp_id, &alias_terms)?;
    get_kp(conn, kp_id)
}
