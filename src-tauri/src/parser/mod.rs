pub mod docx;
pub mod epub;
pub mod fb2;
pub mod mobi;
pub mod pdf;
pub mod text;

use std::path::Path;

#[derive(Debug, Clone)]
pub struct ParsedSection {
    pub title: String,
    pub level: u32,
    pub content: String,
}

#[derive(Debug, Clone)]
pub struct ParsedDoc {
    pub title: String,
    pub format: String,
    pub sections: Vec<ParsedSection>,
    /// 文档没有任何可识别的标题结构，只有一个回退章节
    pub plain: bool,
}

pub fn supported_extensions() -> &'static [&'static str] {
    &["md", "markdown", "txt", "pdf", "docx", "epub", "mobi", "azw3", "fb2"]
}

pub fn is_supported(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| supported_extensions().contains(&e.to_lowercase().as_str()))
        .unwrap_or(false)
}

pub(crate) fn split_sections(fallback_title: &str, text: &str, format: &str) -> ParsedDoc {
    text::split_heuristic(fallback_title, text, format)
}

/// 解析单个文件为章节列表
pub fn parse_file(path: &Path) -> Result<ParsedDoc, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())
        .unwrap_or_default();
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("未命名")
        .to_string();

    match ext.as_str() {
        "md" | "markdown" => {
            let bytes = std::fs::read(path).map_err(|e| format!("读取文件失败: {e}"))?;
            let content = String::from_utf8_lossy(&bytes);
            Ok(text::parse_markdown(&stem, &content))
        }
        "txt" => {
            let bytes = std::fs::read(path).map_err(|e| format!("读取文件失败: {e}"))?;
            let content = decode_text_bytes(&bytes);
            Ok(text::parse_txt(&stem, &content))
        }
        "docx" => {
            let bytes = std::fs::read(path).map_err(|e| format!("读取文件失败: {e}"))?;
            docx::parse_docx(&stem, &bytes)
        }
        "pdf" => {
            let bytes = std::fs::read(path).map_err(|e| format!("读取文件失败: {e}"))?;
            parse_pdf_safe(&stem, &bytes)
        }
        "epub" => {
            let bytes = std::fs::read(path).map_err(|e| format!("读取文件失败: {e}"))?;
            epub::parse_epub(&stem, &bytes)
        }
        "mobi" | "azw3" => {
            let bytes = std::fs::read(path).map_err(|e| format!("读取文件失败: {e}"))?;
            mobi::parse_mobi(&stem, &bytes, &ext)
        }
        "fb2" => {
            let bytes = std::fs::read(path).map_err(|e| format!("读取文件失败: {e}"))?;
            fb2::parse_fb2(&stem, &bytes)
        }
        _ => Err(format!("暂不支持的文件格式: .{ext}")),
    }
}

/// 简单处理 TXT 编码：优先 UTF-8，失败时按 GB18030 尝试
fn decode_text_bytes(bytes: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.trim_start_matches('\u{feff}').to_string();
    }
    // 尝试 GBK 解码（常见中文 TXT 编码）
    match decode_gbk(bytes) {
        Some(s) => s,
        None => String::from_utf8_lossy(bytes).to_string(),
    }
}

/// 非 UTF-8 文本按 GB18030 解码（常见的中文 TXT 编码）
fn decode_gbk(bytes: &[u8]) -> Option<String> {
    let (text, _, had_errors) = encoding_rs::GB18030.decode(bytes);
    if had_errors {
        None
    } else {
        Some(text.trim_start_matches('\u{feff}').to_string())
    }
}

/// PDF 解析库在遇到不支持的字体编码（如 UniGB-UCS2-H）时会 panic，
/// 这里捕获 panic 并转为普通错误，避免中断整批导入。
fn parse_pdf_safe(stem: &str, bytes: &[u8]) -> Result<ParsedDoc, String> {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| pdf::parse_pdf(stem, bytes)));
    match result {
        Ok(r) => r,
        Err(payload) => {
            let msg = if let Some(s) = payload.downcast_ref::<String>() {
                s.clone()
            } else if let Some(s) = payload.downcast_ref::<&str>() {
                (*s).to_string()
            } else {
                "未知错误".to_string()
            };
            Err(format!("PDF 解析失败：{msg}（该 PDF 使用了暂不支持的字体编码或格式损坏）"))
        }
    }
}
