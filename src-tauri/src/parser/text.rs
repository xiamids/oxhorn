use super::{ParsedDoc, ParsedSection};
use regex::Regex;
use std::sync::LazyLock;

static RE_CHAPTER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^第\s*([0-9０-９一二三四五六七八九十百千万零〇两]+)\s*([章回篇部卷])(?:[\s:：、.\-—]*(.*))?$").unwrap()
});
static RE_SECTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^第\s*([0-9０-９一二三四五六七八九十百千万零〇两]+)\s*节(?:[\s:：、.\-—]*(.*))?$").unwrap()
});
static RE_ENGLISH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?i)(chapter|part|section)\s+([0-9]+|[ivxlcdm]+)(\b.*)?$").unwrap()
});
static RE_NUM_DOT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(\d{1,2}(?:\.\d{1,2}){0,3})[\.、．]?\s+(\S.*)$").unwrap()
});
static RE_NUM_CN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(\d{1,2}(?:\.\d{1,2}){0,3})、\s*(\S.*)$").unwrap()
});
static RE_CN_ENUM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[一二三四五六七八九十]+[、.．]\s*(\S.*)$").unwrap()
});

fn atx_heading(line: &str) -> Option<(u32, String)> {
    let t = line.trim_start();
    let hashes = t.chars().take_while(|c| *c == '#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let rest = &t[hashes..];
    if !rest.starts_with(' ') && !rest.starts_with('\t') {
        return None;
    }
    let title = rest.trim().trim_end_matches('#').trim();
    if title.is_empty() {
        return None;
    }
    Some((hashes as u32, title.to_string()))
}

/// 识别文本行是否为标题行，返回 (层级, 标题文本)
pub fn heading_level(line: &str) -> Option<(u32, String)> {
    let t = line.trim();
    if t.is_empty() {
        return None;
    }
    let char_count = t.chars().count();
    if char_count > 60 {
        return None;
    }
    if let Some((lvl, title)) = atx_heading(t) {
        return Some((lvl, title));
    }
    // 以句末标点结尾的通常不是标题
    if t.ends_with(['。', '；', '！', '？', '，', ';', ',', '!', '?']) {
        return None;
    }
    let has_cjk = t.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c));
    if has_cjk && (t.ends_with('：') || t.ends_with(':')) && char_count > 24 {
        return None;
    }
    if RE_CHAPTER.is_match(t) {
        return Some((1, t.to_string()));
    }
    if RE_SECTION.is_match(t) {
        return Some((2, t.to_string()));
    }
    if let Some(caps) = RE_ENGLISH.captures(t) {
        let kind = caps.get(1).map(|m| m.as_str().to_lowercase()).unwrap_or_default();
        let level = if kind == "section" { 2 } else { 1 };
        return Some((level, t.to_string()));
    }
    if let Some(caps) = RE_NUM_DOT.captures(t) {
        let num = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let rest = caps.get(2).map(|m| m.as_str()).unwrap_or("");
        if has_letter_or_cjk(rest) {
            let level = (num.matches('.').count() as u32 + 1).min(4);
            return Some((level, t.to_string()));
        }
    }
    if let Some(caps) = RE_NUM_CN.captures(t) {
        let num = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let rest = caps.get(2).map(|m| m.as_str()).unwrap_or("");
        if has_letter_or_cjk(rest) {
            let level = (num.matches('.').count() as u32 + 1).min(4);
            return Some((level, t.to_string()));
        }
    }
    if let Some(caps) = RE_CN_ENUM.captures(t) {
        let rest = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        if has_letter_or_cjk(rest) && char_count <= 30 {
            return Some((1, t.to_string()));
        }
    }
    None
}

fn has_letter_or_cjk(s: &str) -> bool {
    s.chars().any(|c| c.is_alphabetic() || ('\u{4e00}'..='\u{9fff}').contains(&c))
}

/// 根据启发式规则把纯文本切分为章节
pub fn split_heuristic(fallback_title: &str, text: &str, format: &str) -> ParsedDoc {
    split_internal(fallback_title, text, format, false)
}

fn split_internal(fallback_title: &str, text: &str, format: &str, atx_only: bool) -> ParsedDoc {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = normalized.lines().collect();
    let mut sections: Vec<ParsedSection> = Vec::new();
    let mut cur: Option<(u32, String, Vec<String>)> = None;
    let mut preamble: Vec<String> = Vec::new();
    let mut in_fence = false;

    for line in lines {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
        }
        let heading = if in_fence {
            None
        } else if atx_only {
            atx_heading(line)
        } else {
            heading_level(line)
        };
        if let Some((lvl, title)) = heading {
            if let Some((cl, ct, clines)) = cur.take() {
                sections.push(ParsedSection {
                    title: ct,
                    level: cl,
                    content: normalize_content(&clines),
                });
            }
            cur = Some((lvl, title, Vec::new()));
        } else if let Some((_, _, clines)) = cur.as_mut() {
            clines.push(line.to_string());
        } else {
            preamble.push(line.to_string());
        }
    }
    if let Some((cl, ct, clines)) = cur.take() {
        sections.push(ParsedSection {
            title: ct,
            level: cl,
            content: normalize_content(&clines),
        });
    }

    let preamble_text = normalize_content(&preamble);
    if sections.is_empty() {
        return ParsedDoc {
            title: fallback_title.to_string(),
            format: format.to_string(),
            sections: vec![ParsedSection {
                title: fallback_title.to_string(),
                level: 1,
                content: normalize_content(&[text.to_string()]),
            }],
            plain: true,
        };
    }
    if !preamble_text.is_empty() {
        sections.insert(
            0,
            ParsedSection {
                title: "前言".to_string(),
                level: 1,
                content: preamble_text,
            },
        );
    }
    ParsedDoc {
        title: fallback_title.to_string(),
        format: format.to_string(),
        sections,
        plain: false,
    }
}

fn normalize_content(lines: &[String]) -> String {
    let joined = lines.join("\n");
    // 压缩连续三个以上空行为两个换行
    let mut out = String::with_capacity(joined.len());
    let mut blank_run = 0;
    for line in joined.lines() {
        if line.trim().is_empty() {
            blank_run += 1;
            continue;
        }
        if !out.is_empty() {
            if blank_run >= 1 {
                out.push_str("\n\n");
            } else {
                out.push('\n');
            }
        }
        blank_run = 0;
        out.push_str(line.trim_end());
    }
    out.trim().to_string()
}

pub fn parse_markdown(name: &str, text: &str) -> ParsedDoc {
    // Markdown 只认 ATX 标题（#），避免把列表项当成章节；完全没有标题时再回退到通用启发式
    let doc = split_internal(name, text, "md", true);
    if doc.plain {
        split_heuristic(name, text, "md")
    } else {
        doc
    }
}

/// 去除 Markdown 的行内标记与代码围栏，便于阅读视图展示纯文本
pub fn clean_markdown(content: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut in_fence = false;
    for line in content.lines() {
        let t = line.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            out.push(line.to_string());
            continue;
        }
        let l = line
            .replace("**", "")
            .replace("__", "")
            .replace("~~", "")
            .replace('`', "");
        out.push(l);
    }
    out.join("\n")
}

pub fn parse_txt(name: &str, text: &str) -> ParsedDoc {
    split_heuristic(name, text, "txt")
}
