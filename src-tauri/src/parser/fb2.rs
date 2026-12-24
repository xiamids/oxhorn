use super::{ParsedDoc, ParsedSection};
use quick_xml::events::Event;
use quick_xml::Reader;

fn local_name(name: &str) -> &str {
    match name.rfind(':') {
        Some(i) => &name[i + 1..],
        None => name,
    }
}

fn decode(raw: &str) -> String {
    match quick_xml::escape::unescape(raw) {
        Ok(c) => c.into_owned(),
        Err(_) => raw.to_string(),
    }
}

/// FictionBook (FB2) 解析：按 section 生成章节，title 作为章节名，p 作为正文
pub fn parse_fb2(stem: &str, bytes: &[u8]) -> Result<ParsedDoc, String> {
    let mut reader = Reader::from_reader(bytes);
    reader.config_mut().trim_text(true);
    let mut sections: Vec<ParsedSection> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    let mut in_title = false;
    let mut in_p = false;
    let mut title_buf = String::new();
    let mut p_buf = String::new();
    let mut all_text: Vec<String> = Vec::new();
    let mut buf: Vec<u8> = Vec::new();
    let mut had_title = false;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name = local_name(e.name().as_ref()).to_string();
                match name.as_str() {
                    "section" => {
                        let level = (stack.len() as u32 + 1).min(4);
                        sections.push(ParsedSection {
                            title: String::new(),
                            level,
                            content: String::new(),
                        });
                        stack.push(sections.len() - 1);
                    }
                    "title" => {
                        in_title = true;
                        title_buf.clear();
                    }
                    "p" => {
                        in_p = true;
                        p_buf.clear();
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(t)) => {
                let s = decode(t.as_ref());
                if in_title {
                    title_buf.push_str(&s);
                } else if in_p {
                    p_buf.push_str(&s);
                }
            }
            Ok(Event::End(e)) => {
                let name = local_name(e.name().as_ref()).to_string();
                match name.as_str() {
                    "title" => {
                        in_title = false;
                        let title = title_buf.split_whitespace().collect::<Vec<_>>().join(" ");
                        if let Some(&idx) = stack.last() {
                            if !title.is_empty() && sections[idx].title.is_empty() {
                                sections[idx].title = title;
                                had_title = true;
                            }
                        }
                    }
                    "p" => {
                        if !in_title && in_p {
                            in_p = false;
                            let text = p_buf.split_whitespace().collect::<Vec<_>>().join(" ");
                            if !text.is_empty() {
                                all_text.push(text.clone());
                                if let Some(&idx) = stack.last() {
                                    if !sections[idx].content.is_empty() {
                                        sections[idx].content.push_str("\n\n");
                                    }
                                    sections[idx].content.push_str(&text);
                                }
                            }
                        }
                    }
                    "section" => {
                        stack.pop();
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("FB2 解析失败: {e}")),
            _ => {}
        }
        buf.clear();
    }

    if sections.is_empty() || !had_title {
        let text = all_text.join("\n\n");
        if text.trim().is_empty() {
            return Err("FB2 未提取到文本内容".to_string());
        }
        return Ok(super::text::split_heuristic(stem, &text, "fb2"));
    }
    let mut n = 0;
    for sec in sections.iter_mut() {
        if sec.title.trim().is_empty() {
            n += 1;
            sec.title = format!("第 {n} 节");
        }
    }
    Ok(ParsedDoc {
        title: stem.to_string(),
        format: "fb2".to_string(),
        sections,
        plain: false,
    })
}
