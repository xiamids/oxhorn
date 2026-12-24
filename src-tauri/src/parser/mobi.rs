use super::epub::{html_to_blocks, sections_from_blocks};
use super::ParsedDoc;

fn be_u16(data: &[u8], off: usize) -> u32 {
    if off + 2 > data.len() {
        return 0;
    }
    u16::from_be_bytes([data[off], data[off + 1]]) as u32
}

fn be_u32(data: &[u8], off: usize) -> u32 {
    if off + 4 > data.len() {
        return 0;
    }
    u32::from_be_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]])
}

/// PalmDOC LZ77 解压
pub fn palmdoc_decompress(data: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::with_capacity(data.len() * 2);
    let mut i = 0usize;
    while i < data.len() {
        let b = data[i];
        i += 1;
        match b {
            0x00 => {
                if i < data.len() {
                    out.push(data[i]);
                    i += 1;
                }
            }
            0x01..=0x08 => {
                let n = b as usize;
                let end = (i + n).min(data.len());
                out.extend_from_slice(&data[i..end]);
                i = end;
            }
            0x09..=0x7F => out.push(b),
            0x80..=0xBF => {
                if i >= data.len() {
                    break;
                }
                let b2 = data[i];
                i += 1;
                let pair = ((b as u16) << 8) | b2 as u16;
                let distance = ((pair >> 3) & 0x07FF) as usize;
                let length = (pair & 0x07) as usize + 3;
                if distance == 0 || distance > out.len() {
                    continue;
                }
                for _ in 0..length {
                    let c = out[out.len() - distance];
                    out.push(c);
                }
            }
            0xC0..=0xFF => {
                out.push(b' ');
                out.push(b ^ 0x80);
            }
            _ => out.push(b),
        }
    }
    out
}

fn decode_text(bytes: &[u8], utf8: bool) -> String {
    if utf8 {
        String::from_utf8_lossy(bytes).into_owned()
    } else {
        encoding_rs::WINDOWS_1252.decode(bytes).0.into_owned()
    }
}

pub fn parse_mobi(stem: &str, bytes: &[u8], format: &str) -> Result<ParsedDoc, String> {
    if bytes.len() < 86 {
        return Err("MOBI/AZW3 文件过短".to_string());
    }
    let num_records = be_u16(bytes, 76) as usize;
    if num_records < 2 || 78 + num_records * 8 > bytes.len() {
        return Err("MOBI/AZW3 文件头损坏".to_string());
    }
    let rec_offset = |i: usize| -> usize { be_u32(bytes, 78 + i * 8) as usize };
    let rec0_start = rec_offset(0);
    let rec0_end = if num_records > 1 { rec_offset(1) } else { bytes.len() };
    if rec0_start >= bytes.len() || rec0_end <= rec0_start || rec0_end > bytes.len() {
        return Err("MOBI/AZW3 记录表损坏".to_string());
    }
    let rec0 = &bytes[rec0_start..rec0_end];
    if rec0.len() < 24 {
        return Err("MOBI/AZW3 记录 0 过短".to_string());
    }
    let compression = be_u16(rec0, 0);
    let text_length = be_u32(rec0, 4) as usize;
    let text_records = be_u16(rec0, 8) as usize;
    let encryption = be_u16(rec0, 12);
    if encryption != 0 {
        return Err("该电子书带有 DRM 加密，暂不支持解析".to_string());
    }
    if !(compression == 1 || compression == 2) {
        return Err(format!("暂不支持的 MOBI 压缩方式: {compression}"));
    }
    if text_records == 0 || 1 + text_records > num_records {
        return Err("MOBI/AZW3 文本记录数量异常".to_string());
    }

    let mut utf8 = true;
    if rec0.len() >= 28 && &rec0[16..20] == b"MOBI" {
        let encoding = be_u32(rec0, 16 + 12);
        utf8 = encoding == 65001;
    }

    let mut raw: Vec<u8> = Vec::with_capacity(text_length.min(64 * 1024 * 1024));
    for i in 1..=text_records {
        let start = rec_offset(i);
        let end = if i + 1 < num_records { rec_offset(i + 1) } else { bytes.len() };
        if start >= bytes.len() || end <= start || end > bytes.len() {
            continue;
        }
        let chunk = &bytes[start..end];
        match compression {
            1 => raw.extend_from_slice(chunk),
            _ => raw.extend_from_slice(&palmdoc_decompress(chunk)),
        }
        if raw.len() >= text_length {
            break;
        }
    }
    if text_length > 0 && raw.len() > text_length {
        raw.truncate(text_length);
    }
    let text = decode_text(&raw, utf8);
    if text.trim().is_empty() {
        return Err("MOBI/AZW3 未提取到文本".to_string());
    }
    let blocks = html_to_blocks(&text);
    Ok(sections_from_blocks(stem, &blocks, format))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_palmdoc_decompress_literals_and_backrefs() {
        // 0x05 => copy 5 literal bytes "hello"; 0x80 0x08 => backref distance 1, length 3 -> "ooo"
        let data = [0x05, b'h', b'e', b'l', b'l', b'o', 0x80, 0x08];
        assert_eq!(String::from_utf8(palmdoc_decompress(&data)).unwrap(), "helloooo");
    }
}
