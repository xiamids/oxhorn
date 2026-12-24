use super::{ParsedDoc, ParsedSection};
use regex::Regex;
use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::sync::LazyLock;
use zip::ZipArchive;

static RE_ROOTFILE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"full-path\s*=\s*["']([^"']+)["']"#).unwrap());
static RE_ITEM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?is)<item\b[^>]*>"#).unwrap());
static RE_ITEMREF: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?is)<itemref\b[^>]*>"#).unwrap());
static RE_TITLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?is)<title[^>]*>(.*?)</title>"#).unwrap());
static RE_NCX_TOKENS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?is)<text[^>]*>([^<]*)</text>|<content[^>]*src\s*=\s*["']([^"']+)["']"#).unwrap()
});

fn attr_of(tag: &str, name: &str) -> Option<String> {
    let re = Regex::new(&format!(r#"(?i)\b{}\s*=\s*("([^"]*)"|'([^']*)')"#, regex::escape(name))).ok()?;
    let caps = re.captures(tag)?;
    caps.get(2).or_else(|| caps.get(3)).map(|m| m.as_str().to_string())
}

pub(crate) fn decode_entities(s: &str) -> String {
    let pre = s.replace("&nbsp;", " ").replace("&#160;", " ");
    match quick_xml::escape::unescape(&pre) {
        Ok(c) => c.into_owned(),
        Err(_) => pre,
    }
}

fn flush_block(buf: &mut String, heading: &mut Option<u32>, blocks: &mut Vec<(Option<u32>, String)>) {
    let text = buf.split_whitespace().collect::<Vec<_>>().join(" ");
    buf.clear();
    if text.is_empty() {
        *heading = None;
        return;
    }
    let h = heading.take();
    blocks.push((h, text));
}

/// 轻量 HTML/XHTML 解析：提取标题（h1-h6）与段落文本
pub(crate) fn html_to_blocks(html: &str) -> Vec<(Option<u32>, String)> {
    let mut blocks: Vec<(Option<u32>, String)> = Vec::new();
    let mut buf = String::new();
    let mut heading: Option<u32> = None;
    let mut skip: Vec<String> = Vec::new();
    let bytes = html.as_bytes();
    let mut i = 0usize;

    while i < html.len() {
        if bytes[i] == b'<' {
            let Some(rel_end) = html[i + 1..].find('>') else { break };
            let tag_raw = &html[i + 1..i + 1 + rel_end];
            i = i + 1 + rel_end + 1;
            let tag = tag_raw.trim();
            if tag.is_empty() || tag.starts_with('!') || tag.starts_with('?') {
                continue;
            }
            let closing = tag.starts_with('/');
            let inner = if closing { &tag[1..] } else { tag };
            let name: String = inner
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric())
                .collect::<String>()
                .to_ascii_lowercase();
            let tag_name = name.as_str();
            let self_closing = tag.ends_with('/');
            let is_heading = matches!(tag_name, "h1" | "h2" | "h3" | "h4" | "h5" | "h6");
            let is_block = matches!(
                tag_name,
                "p" | "div" | "li" | "blockquote" | "tr" | "td" | "pre" | "section" | "article" | "br" | "hr"
            );
            let is_skip_root = matches!(tag_name, "script" | "style" | "head" | "svg" | "title");

            if closing {
                if let Some(last) = skip.last() {
                    if last == tag_name {
                        skip.pop();
                    }
                    continue;
                }
                if is_heading {
                    flush_block(&mut buf, &mut heading, &mut blocks);
                } else if is_block {
                    flush_block(&mut buf, &mut heading, &mut blocks);
                }
            } else if !skip.is_empty() {
                if is_skip_root && !self_closing {
                    skip.push(tag_name.to_string());
                }
            } else if is_skip_root {
                if !self_closing {
                    skip.push(tag_name.to_string());
                }
            } else if is_heading {
                flush_block(&mut buf, &mut heading, &mut blocks);
                heading = tag_name[1..].parse::<u32>().ok();
            } else if is_block {
                flush_block(&mut buf, &mut heading, &mut blocks);
            }
        } else {
            let next = html[i..].find('<').map(|p| i + p).unwrap_or(html.len());
            let chunk = &html[i..next];
            i = next;
            if skip.is_empty() {
                buf.push_str(&decode_entities(chunk));
            }
        }
    }
    flush_block(&mut buf, &mut heading, &mut blocks);
    blocks
}

fn read_zip_file(zip: &mut ZipArchive<Cursor<&[u8]>>, name: &str) -> Option<Vec<u8>> {
    let mut f = zip.by_name(name).ok()?;
    let mut data = Vec::new();
    f.read_to_end(&mut data).ok()?;
    Some(data)
}

fn normalize_path(base_dir: &str, href: &str) -> String {
    let href = href.split('#').next().unwrap_or(href);
    let raw = if href.starts_with('/') {
        href.trim_start_matches('/').to_string()
    } else if base_dir.is_empty() {
        href.to_string()
    } else {
        format!("{base_dir}/{href}")
    };
    let mut parts: Vec<&str> = Vec::new();
    for seg in raw.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

fn parse_blocks_into_sections(
    blocks: &[(Option<u32>, String)],
    sections: &mut Vec<ParsedSection>,
    preamble: &mut Vec<String>,
) -> bool {
    let mut had_heading = false;
    for (h, text) in blocks {
        if let Some(level) = h {
            had_heading = true;
            sections.push(ParsedSection {
                title: text.clone(),
                level: (*level).clamp(1, 6),
                content: String::new(),
            });
        } else if let Some(last) = sections.last_mut() {
            if !last.content.is_empty() {
                last.content.push_str("

");
            }
            last.content.push_str(text);
        } else {
            preamble.push(text.clone());
        }
    }
    had_heading
}

pub fn parse_epub(stem: &str, bytes: &[u8]) -> Result<ParsedDoc, String> {
    let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("无法打开 EPUB 压缩包: {e}"))?;
    let container = read_zip_file(&mut zip, "META-INF/container.xml")
        .ok_or_else(|| "EPUB 缺少 META-INF/container.xml".to_string())?;
    let container_str = String::from_utf8_lossy(&container);
    let rootfile = RE_ROOTFILE
        .captures(&container_str)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
        .ok_or_else(|| "EPUB container.xml 中未找到 rootfile".to_string())?;

    let opf_bytes = read_zip_file(&mut zip, &rootfile).ok_or_else(|| format!("EPUB 缺少 OPF 文件: {rootfile}"))?;
    let opf = String::from_utf8_lossy(&opf_bytes);
    let base_dir = rootfile.rsplit_once('/').map(|(d, _)| d).unwrap_or("").to_string();

    struct ManifestItem {
        href: String,
        media_type: String,
        properties: String,
    }
    let mut manifest: HashMap<String, ManifestItem> = HashMap::new();
    for m in RE_ITEM.find_iter(&opf) {
        let tag = m.as_str();
        let Some(id) = attr_of(tag, "id") else { continue };
        let href = attr_of(tag, "href").unwrap_or_default();
        let media_type = attr_of(tag, "media-type").unwrap_or_default();
        let properties = attr_of(tag, "properties").unwrap_or_default();
        manifest.insert(
            id,
            ManifestItem {
                href,
                media_type,
                properties,
            },
        );
    }
    let mut spine_ids: Vec<String> = Vec::new();
    for m in RE_ITEMREF.find_iter(&opf) {
        if let Some(idref) = attr_of(m.as_str(), "idref") {
            spine_ids.push(idref);
        }
    }
    if spine_ids.is_empty() {
        return Err("EPUB 的 OPF 中没有 spine 阅读顺序".to_string());
    }

    // 读取 NCX 目录（EPUB2），用作章节标题回退
    let mut toc_labels: HashMap<String, String> = HashMap::new();
    if let Some(ncx_item) = manifest
        .values()
        .find(|i| i.media_type == "application/x-dtbncx+xml")
    {
        let ncx_path = normalize_path(&base_dir, &ncx_item.href);
        if let Some(ncx_bytes) = read_zip_file(&mut zip, &ncx_path) {
            let ncx = String::from_utf8_lossy(&ncx_bytes);
            let mut pending: Option<String> = None;
            for caps in RE_NCX_TOKENS.captures_iter(&ncx) {
                if let Some(t) = caps.get(1) {
                    pending = Some(decode_entities(t.as_str()).trim().to_string());
                } else if let Some(s) = caps.get(2) {
                    if let Some(label) = pending.take() {
                        let key = s.as_str().split('#').next().unwrap_or("").rsplit('/').next().unwrap_or("").to_string();
                        toc_labels.insert(key, label);
                    }
                }
            }
        }
    }

    let mut sections: Vec<ParsedSection> = Vec::new();
    let mut preamble: Vec<String> = Vec::new();
    let mut any_heading = false;
    let mut combined_text = String::new();
    let mut file_index = 0usize;

    for id in &spine_ids {
        let Some(item) = manifest.get(id) else { continue };
        if item.properties.split_whitespace().any(|p| p == "nav") {
            continue;
        }
        let path = normalize_path(&base_dir, &item.href);
        let Some(data) = read_zip_file(&mut zip, &path) else { continue };
        let html = String::from_utf8_lossy(&data).into_owned();
        let blocks = html_to_blocks(&html);
        if blocks.is_empty() {
            continue;
        }
        file_index += 1;
        combined_text.push_str(
            &blocks
                .iter()
                .map(|(_, t)| t.as_str())
                .collect::<Vec<_>>()
                .join("\n\n"),
        );
        combined_text.push_str("\n\n");
        let key = item.href.split('#').next().unwrap_or("").rsplit('/').next().unwrap_or("");
        let file_title = toc_labels
            .get(key)
            .cloned()
            .or_else(|| html_title(&html))
            .unwrap_or_else(|| format!("第 {file_index} 部分"));
        let file_has_heading = blocks.iter().any(|(h, _)| h.is_some());
        if file_has_heading {
            any_heading = true;
            parse_blocks_into_sections(&blocks, &mut sections, &mut preamble);
        } else {
            let content = blocks
                .iter()
                .map(|(_, t)| t.as_str())
                .collect::<Vec<_>>()
                .join("

");
            sections.push(ParsedSection {
                title: file_title,
                level: 1,
                content,
            });
        }
    }

    if sections.is_empty() {
        if combined_text.trim().is_empty() {
            return Err("EPUB 中没有可提取的文本（可能是纯图片/扫描版电子书）".to_string());
        }
        return Ok(super::text::split_heuristic(stem, &combined_text, "epub"));
    }
    if !any_heading && file_index <= 1 {
        return Ok(super::text::split_heuristic(stem, &combined_text, "epub"));
    }
    let pre = preamble.join("\n\n");
    if !pre.trim().is_empty() {
        sections.insert(
            0,
            ParsedSection {
                title: "前言".to_string(),
                level: 1,
                content: pre,
            },
        );
    }
    Ok(ParsedDoc {
        title: stem.to_string(),
        format: "epub".to_string(),
        sections,
        plain: false,
    })
}

pub(crate) fn html_title(html: &str) -> Option<String> {
    RE_TITLE
        .captures(html)
        .and_then(|c| c.get(1))
        .map(|m| decode_entities(m.as_str()).trim().to_string())
        .filter(|s| !s.is_empty())
}

/// 把 HTML 块列表直接组装为章节（供 MOBI 等格式复用）
pub(crate) fn sections_from_blocks(stem: &str, blocks: &[(Option<u32>, String)], format: &str) -> ParsedDoc {
    if blocks.is_empty() {
        return ParsedDoc {
            title: stem.to_string(),
            format: format.to_string(),
            sections: vec![ParsedSection {
                title: stem.to_string(),
                level: 1,
                content: String::new(),
            }],
            plain: true,
        };
    }
    let mut sections: Vec<ParsedSection> = Vec::new();
    let mut preamble: Vec<String> = Vec::new();
    let had_heading = parse_blocks_into_sections(blocks, &mut sections, &mut preamble);
    let combined = blocks
        .iter()
        .map(|(_, t)| t.as_str())
        .collect::<Vec<_>>()
        .join("\n\n");
    if !had_heading {
        return super::text::split_heuristic(stem, &combined, format);
    }
    let pre = preamble.join("\n\n");
    if !pre.trim().is_empty() {
        sections.insert(
            0,
            ParsedSection {
                title: "前言".to_string(),
                level: 1,
                content: pre,
            },
        );
    }
    ParsedDoc {
        title: stem.to_string(),
        format: format.to_string(),
        sections,
        plain: false,
    }
}
