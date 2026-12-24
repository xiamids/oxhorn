use super::{split_sections, ParsedDoc, ParsedSection};
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use std::io::{Cursor, Read};
use zip::ZipArchive;

fn local_name(name: &str) -> &str {
    match name.rfind(':') {
        Some(i) => &name[i + 1..],
        None => name,
    }
}

fn get_attr(e: &BytesStart, name: &str) -> Option<String> {
    for a in e.attributes().flatten() {
        if local_name(a.key.as_ref()) == name {
            return Some(a.value.as_ref().to_string());
        }
    }
    None
}

fn decode_text(raw: &str) -> String {
    match quick_xml::escape::unescape(raw) {
        Ok(s) => s.into_owned(),
        Err(_) => raw.to_string(),
    }
}

pub(crate) fn style_heading_level(style: &str, outline: Option<u32>) -> Option<u32> {
    if let Some(o) = outline {
        if o < 6 {
            return Some(o + 1);
        }
    }
    let s: String = style
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if s.is_empty() {
        return None;
    }
    if s == "title" || s == "标题" {
        return Some(1);
    }
    for prefix in ["heading", "标题", "hd"] {
        if let Some(rest) = s.strip_prefix(prefix) {
            let digits: String = rest.chars().filter(|c| c.is_ascii_digit()).collect();
            if let Ok(n) = digits.parse::<u32>() {
                if (1..=6).contains(&n) {
                    return Some(n);
                }
            }
        }
    }
    None
}

struct Para {
    text: String,
    style: Option<String>,
    outline: Option<u32>,
}

fn parse_document_xml(xml: &[u8]) -> Result<Vec<Para>, String> {
    let mut reader = Reader::from_reader(xml);
    reader.config_mut().trim_text(false);
    let mut buf: Vec<u8> = Vec::new();
    let mut paras: Vec<Para> = Vec::new();
    let mut cur: Option<Para> = None;
    let mut in_text = false;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name = local_name(e.name().as_ref()).to_string();
                match name.as_str() {
                    "p" => {
                        cur = Some(Para {
                            text: String::new(),
                            style: None,
                            outline: None,
                        });
                    }
                    "pStyle" => {
                        if let (Some(p), Some(v)) = (cur.as_mut(), get_attr(&e, "val")) {
                            p.style = Some(v);
                        }
                    }
                    "outlineLvl" => {
                        if let (Some(p), Some(v)) = (cur.as_mut(), get_attr(&e, "val")) {
                            if let Ok(n) = v.trim().parse::<u32>() {
                                p.outline = Some(n);
                            }
                        }
                    }
                    "t" => in_text = true,
                    "tab" => {
                        if let Some(p) = cur.as_mut() {
                            p.text.push('\t');
                        }
                    }
                    "br" | "cr" => {
                        if let Some(p) = cur.as_mut() {
                            p.text.push('\n');
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let name = local_name(e.name().as_ref()).to_string();
                match name.as_str() {
                    "pStyle" => {
                        if let (Some(p), Some(v)) = (cur.as_mut(), get_attr(&e, "val")) {
                            p.style = Some(v);
                        }
                    }
                    "outlineLvl" => {
                        if let (Some(p), Some(v)) = (cur.as_mut(), get_attr(&e, "val")) {
                            if let Ok(n) = v.trim().parse::<u32>() {
                                p.outline = Some(n);
                            }
                        }
                    }
                    "tab" => {
                        if let Some(p) = cur.as_mut() {
                            p.text.push('\t');
                        }
                    }
                    "br" | "cr" => {
                        if let Some(p) = cur.as_mut() {
                            p.text.push('\n');
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(t)) => {
                if in_text {
                    if let Some(p) = cur.as_mut() {
                        p.text.push_str(&decode_text(t.as_ref()));
                    }
                }
            }
            Ok(Event::End(e)) => {
                let name = local_name(e.name().as_ref()).to_string();
                match name.as_str() {
                    "t" => in_text = false,
                    "p" => {
                        if let Some(p) = cur.take() {
                            let trimmed = p.text.trim().to_string();
                            if !trimmed.is_empty() {
                                paras.push(Para {
                                    text: trimmed,
                                    style: p.style,
                                    outline: p.outline,
                                });
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("DOCX 解析失败: {e}")),
            _ => {}
        }
        buf.clear();
    }
    Ok(paras)
}

pub fn parse_docx(name: &str, bytes: &[u8]) -> Result<ParsedDoc, String> {
    let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("无法打开 DOCX 压缩包: {e}"))?;
    let mut xml = Vec::new();
    {
        let mut file = zip
            .by_name("word/document.xml")
            .map_err(|_| "DOCX 缺少 word/document.xml".to_string())?;
        file.read_to_end(&mut xml).map_err(|e| e.to_string())?;
    }
    let paras = parse_document_xml(&xml)?;
    let mut sections: Vec<ParsedSection> = Vec::new();
    let mut cur: Option<(u32, String, Vec<String>)> = None;
    let mut preamble: Vec<String> = Vec::new();
    let mut found_heading = false;

    for p in &paras {
        let lvl = p
            .style
            .as_deref()
            .and_then(|s| style_heading_level(s, p.outline))
            .or_else(|| if p.style.is_none() { style_heading_level("", p.outline) } else { None });
        if let Some(level) = lvl {
            found_heading = true;
            if let Some((cl, ct, clines)) = cur.take() {
                sections.push(ParsedSection {
                    title: ct,
                    level: cl,
                    content: clines.join("\n\n"),
                });
            }
            cur = Some((level, p.text.clone(), Vec::new()));
        } else if let Some((_, _, clines)) = cur.as_mut() {
            clines.push(p.text.clone());
        } else {
            preamble.push(p.text.clone());
        }
    }
    if let Some((cl, ct, clines)) = cur.take() {
        sections.push(ParsedSection {
            title: ct,
            level: cl,
            content: clines.join("\n\n"),
        });
    }

    if !found_heading || sections.is_empty() {
        let full = paras.iter().map(|p| p.text.as_str()).collect::<Vec<_>>().join("\n\n");
        return Ok(split_sections(name, &full, "docx"));
    }
    let pre_text = preamble.join("\n\n");
    if !pre_text.trim().is_empty() {
        sections.insert(
            0,
            ParsedSection {
                title: "前言".to_string(),
                level: 1,
                content: pre_text,
            },
        );
    }
    Ok(ParsedDoc {
        title: name.to_string(),
        format: "docx".to_string(),
        sections,
        plain: false,
    })
}
