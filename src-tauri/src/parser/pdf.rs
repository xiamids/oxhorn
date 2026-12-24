use super::{ParsedDoc, ParsedSection};
use crate::knowledge::find_all_ci;
use lopdf::{decode_text_string, Document, Outline};

fn outline_entries(outlines: &[Outline], level: u32, out: &mut Vec<(u32, String)>) {
    for o in outlines {
        match o {
            Outline::Destination(dest) => {
                let title = dest
                    .title()
                    .ok()
                    .and_then(|obj| decode_text_string(obj).ok())
                    .map(|t| t.trim().to_string())
                    .unwrap_or_default();
                if !title.is_empty() {
                    out.push((level.min(4), title));
                }
            }
            Outline::SubOutlines(children) => outline_entries(children, level + 1, out),
        }
    }
}

fn read_outline(bytes: &[u8]) -> Vec<(u32, String)> {
    let mut out = Vec::new();
    if let Ok(doc) = Document::load_mem(bytes) {
        let mut named = indexmap::IndexMap::new();
        if let Ok(Some(items)) = doc.get_outlines(None, None, &mut named) {
            outline_entries(&items, 1, &mut out);
        }
    }
    out
}

fn locate_title(text: &str, title: &str, from: usize) -> Option<usize> {
    if from >= text.len() {
        return None;
    }
    let hay = &text[from..];
    let compact_title: String = title.chars().filter(|c| !c.is_whitespace()).collect();
    let norms = [
        title.to_string(),
        title.split_whitespace().collect::<Vec<_>>().join(" "),
        compact_title,
    ];
    for n in norms {
        if n.is_empty() {
            continue;
        }
        let hits = find_all_ci(hay, &n);
        if let Some((s, _)) = hits.first() {
            return Some(from + *s);
        }
    }
    None
}

fn is_cjk(c: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&c) || "，。、；：！？（）《》“”‘’".contains(c)
}

fn is_sentence_end(c: char) -> bool {
    ".!?。！？…:：;；\"'”’）)".contains(c)
}

fn starts_new_block(line: &str) -> bool {
    let t = line.trim_start();
    if t.starts_with(['•', '·', '-', '—', '*', '·']) {
        return true;
    }
    let head: String = t.chars().take(4).collect();
    if head.starts_with('第') && head.chars().any(|c| matches!(c, '章' | '节' | '篇' | '部')) {
        return true;
    }
    let digits: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
    if !digits.is_empty() {
        let rest = t[digits.len()..].chars().next();
        if matches!(rest, Some('.') | Some('、') | Some(')') | Some('）')) {
            return true;
        }
    }
    false
}

/// 单独成段的标题行：章节标题、“全大写”的英文标题
fn is_heading_line(s: &str) -> bool {
    let t = s.trim();
    let n = t.chars().count();
    if n == 0 || n > 40 || is_sentence_end(t.chars().last().unwrap()) {
        return false;
    }
    if t.starts_with('第') && t.chars().any(|c| matches!(c, '章' | '节' | '篇')) {
        return true;
    }
    let has_upper = t.chars().any(|c| c.is_uppercase());
    has_upper && t.chars().all(|c| !c.is_alphabetic() || c.is_uppercase())
}

/// PDF 提取的文本按排版硬换行，这里把同一段落内的断行合并回自然段
fn reflow(raw: &str) -> String {
    let mut paras: Vec<String> = Vec::new();
    let mut cur = String::new();
    let flush = |cur: &mut String, paras: &mut Vec<String>| {
        let t = cur.trim();
        if !t.is_empty() {
            paras.push(t.to_string());
        }
        cur.clear();
    };
    for line in raw.lines() {
        let t = line.trim();
        if t.is_empty() {
            flush(&mut cur, &mut paras);
            continue;
        }
        if cur.is_empty() {
            cur.push_str(t);
        } else {
            let last = cur.chars().last().unwrap();
            let first = t.chars().next().unwrap();
            if is_sentence_end(last) || starts_new_block(t) {
                flush(&mut cur, &mut paras);
                cur.push_str(t);
            } else if is_cjk(last) || is_cjk(first) {
                cur.push_str(t);
            } else {
                cur.push(' ');
                cur.push_str(t);
            }
        }
        if is_heading_line(&cur) {
            flush(&mut cur, &mut paras);
        }
    }
    flush(&mut cur, &mut paras);
    paras.join("\n\n")
}

pub fn parse_pdf(stem: &str, bytes: &[u8]) -> Result<ParsedDoc, String> {
    let pages = pdf_extract::extract_text_from_mem_by_pages(bytes)
        .map_err(|e| format!("PDF 文本提取失败: {e}"))?;
    let text = reflow(
        &pages
            .iter()
            .map(|p| p.trim())
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n"),
    );
    if text.trim().is_empty() {
        return Err("PDF 未能提取到文本（可能是扫描版 PDF）".to_string());
    }

    let outline = read_outline(bytes);
    if !outline.is_empty() {
        // 按顺序定位每个书签标题在正文中的位置
        let mut located: Vec<(u32, String, usize)> = Vec::new();
        let mut cursor = 0usize;
        for (level, title) in &outline {
            if let Some(pos) = locate_title(&text, title, cursor) {
                located.push((*level, title.clone(), pos));
                cursor = pos + title.len().min(200);
            }
        }
        if located.len() >= 2 || (located.len() == 1 && outline.len() == 1) {
            let mut sections: Vec<ParsedSection> = Vec::new();
            let first_pos = located[0].2;
            let pre = text[..first_pos].trim();
            if !pre.is_empty() {
                sections.push(ParsedSection {
                    title: "前言".to_string(),
                    level: 1,
                    content: pre.to_string(),
                });
            }
            for (i, (level, title, pos)) in located.iter().enumerate() {
                let body_start = text[*pos..]
                    .find('\n')
                    .map(|n| *pos + n + 1)
                    .unwrap_or_else(|| (*pos + title.len()).min(text.len()));
                let body_end = located.get(i + 1).map(|x| x.2).unwrap_or(text.len());
                let content = if body_start <= body_end {
                    text[body_start..body_end].trim().to_string()
                } else {
                    String::new()
                };
                sections.push(ParsedSection {
                    title: title.clone(),
                    level: *level,
                    content,
                });
            }
            if !sections.is_empty() {
                return Ok(ParsedDoc {
                    title: stem.to_string(),
                    format: "pdf".to_string(),
                    sections,
                    plain: false,
                });
            }
        }
    }

    // 无可用书签：回退到正文标题启发式
    Ok(super::text::split_heuristic(stem, &text, "pdf"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_reflow_merges_wrapped_lines() {
        let raw = "The Complete Guide to\nMastering Claude, Claude Code\n\nSubscribe now\nFor more";
        let out = reflow(raw);
        assert!(out.contains("The Complete Guide to Mastering Claude, Claude Code"));
        assert!(out.contains("Subscribe now For more"));
    }

    #[test]
    fn test_reflow_cjk_and_blocks() {
        let raw = "这是一段被硬换行的中文\n正文继续在这里。\n第一章 绪论\n这是下一段。\n1. 列表项一\n2. 列表项二";
        let out = reflow(raw);
        assert!(out.contains("这是一段被硬换行的中文正文继续在这里。"));
        assert!(out.contains("\n\n第一章 绪论\n\n"));
        assert!(out.contains("\n\n1. 列表项一"));
    }
}
