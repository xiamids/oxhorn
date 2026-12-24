use crate::db::now_ts;
use crate::models::*;
use md5::{Digest, Md5};
use regex::Regex;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::LazyLock;
use std::time::Duration;

pub const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";

const MIXIN_KEY_ENC_TAB: [usize; 64] = [
    46, 47, 18, 2, 53, 8, 23, 32, 15, 50, 10, 31, 58, 3, 45, 35, 27, 43, 5, 49, 33, 9, 42, 19, 29, 28,
    14, 39, 12, 38, 41, 13, 37, 48, 7, 16, 24, 55, 40, 61, 26, 17, 0, 1, 60, 51, 30, 4, 22, 25, 54,
    21, 56, 59, 6, 63, 57, 62, 11, 36, 20, 34, 44, 52,
];

static RE_TAGS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]+>").unwrap());
static RE_BV: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"BV[0-9A-Za-z]{10}").unwrap());
static RE_AV: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(?:^|[^a-z0-9])av(\d{1,12})").unwrap());

pub fn http_client() -> reqwest::blocking::Client {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(12))
        .connect_timeout(Duration::from_secs(6))
        .user_agent(UA)
        .build()
        .unwrap_or_else(|_| reqwest::blocking::Client::new())
}

fn get_mixin_key(orig: &str) -> String {
    let chars: Vec<char> = orig.chars().collect();
    let mut out = String::new();
    for &idx in MIXIN_KEY_ENC_TAB.iter() {
        if let Some(c) = chars.get(idx) {
            out.push(*c);
        }
        if out.len() >= 32 {
            break;
        }
    }
    out
}

/// 计算 B 站 WBI 签名，返回 (排序后的查询串, w_rid)
pub fn wbi_sign(params: &BTreeMap<String, String>, img_key: &str, sub_key: &str) -> (String, String) {
    let mixin = get_mixin_key(&format!("{img_key}{sub_key}"));
    let mut p = params.clone();
    p.insert("wts".to_string(), chrono::Utc::now().timestamp().to_string());
    let items: Vec<(&String, &String)> = p.iter().collect();
    let query: String = items
        .iter()
        .map(|(k, v)| {
            let clean: String = v.chars().filter(|c| !"!'()*".contains(*c)).collect();
            format!("{}={}", urlencoding::encode(k), urlencoding::encode(&clean))
        })
        .collect::<Vec<_>>()
        .join("&");
    let mut hasher = Md5::new();
    hasher.update(format!("{query}{mixin}").as_bytes());
    let digest: [u8; 16] = hasher.finalize().into();
    let w_rid: String = digest.iter().map(|b| format!("{:02x}", b)).collect();
    (query, w_rid)
}

fn strip_html(s: &str) -> String {
    let no_tags = RE_TAGS.replace_all(s, "");
    let unescaped = no_tags
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .replace("&#x27;", "'");
    unescaped.trim().to_string()
}

fn parse_duration(s: &str) -> Option<i64> {
    let parts: Vec<&str> = s.trim().split(':').collect();
    if parts.is_empty() || parts.len() > 3 {
        return None;
    }
    let mut total = 0i64;
    for p in parts {
        let n: i64 = p.trim().parse().ok()?;
        total = total * 60 + n;
    }
    Some(total)
}

fn overlap_ratio(query: &str, text_lower: &str) -> f64 {
    let tokens: Vec<&str> = query.split_whitespace().collect();
    if tokens.is_empty() {
        return 0.0;
    }
    let mut sum = 0.0;
    for tok in &tokens {
        let chars: Vec<char> = tok.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
        if chars.is_empty() {
            continue;
        }
        let hits = chars.iter().filter(|c| text_lower.contains(**c)).count();
        sum += hits as f64 / chars.len() as f64;
    }
    sum / tokens.len() as f64
}

pub fn score_candidate(query: &str, title: &str, description: &str, play: Option<i64>, duration: Option<i64>) -> f64 {
    let title_lower = title.to_lowercase();
    let desc_lower = description.to_lowercase();
    let title_ratio = overlap_ratio(query, &title_lower);
    let desc_ratio = overlap_ratio(query, &desc_lower);
    let pop = play
        .map(|p| ((p.max(0) as f64 + 1.0).log10() / 6.0).clamp(0.0, 1.0))
        .unwrap_or(0.0);
    let dur = duration
        .map(|d| if (60..=7200).contains(&d) { 1.0 } else { 0.4 })
        .unwrap_or(0.3);
    ((0.4 * title_ratio + 0.25 * desc_ratio + 0.15 * dur + 0.2 * pop) * 1000.0).round() / 10.0
}

fn normalize_cover(pic: Option<&str>) -> Option<String> {
    pic.map(|p| {
        if p.starts_with("//") {
            format!("https:{p}")
        } else {
            p.to_string()
        }
    })
}

fn bilibili_wbi_keys(client: &reqwest::blocking::Client) -> Result<(String, String), String> {
    let v: Value = client
        .get("https://api.bilibili.com/x/web-interface/nav")
        .header("Referer", "https://www.bilibili.com/")
        .send()
        .map_err(|e| format!("无法连接 B 站: {e}"))?
        .json()
        .map_err(|e| format!("B 站返回格式异常: {e}"))?;
    let img = v
        .pointer("/data/wbi_img/img_url")
        .and_then(|x| x.as_str())
        .ok_or_else(|| "未能获取 B 站 WBI 密钥".to_string())?;
    let sub = v
        .pointer("/data/wbi_img/sub_url")
        .and_then(|x| x.as_str())
        .ok_or_else(|| "未能获取 B 站 WBI 密钥".to_string())?;
    let key_of = |u: &str| -> String {
        u.rsplit('/')
            .next()
            .unwrap_or(u)
            .split('.')
            .next()
            .unwrap_or(u)
            .to_string()
    };
    Ok((key_of(img), key_of(sub)))
}

pub fn bilibili_search(
    client: &reqwest::blocking::Client,
    query: &str,
    limit: usize,
) -> Result<Vec<VideoCandidate>, String> {
    let (img_key, sub_key) = bilibili_wbi_keys(client)?;
    let mut params_map = BTreeMap::new();
    params_map.insert("search_type".to_string(), "video".to_string());
    params_map.insert("keyword".to_string(), query.to_string());
    params_map.insert("page".to_string(), "1".to_string());
    params_map.insert("page_size".to_string(), limit.to_string());
    params_map.insert("order".to_string(), "totalrank".to_string());
    params_map.insert("platform".to_string(), "pc".to_string());
    let (q, w_rid) = wbi_sign(&params_map, &img_key, &sub_key);
    let url = format!("https://api.bilibili.com/x/web-interface/search/type?{q}&w_rid={w_rid}");
    let v: Value = client
        .get(&url)
        .header("Referer", "https://www.bilibili.com/")
        .header("Origin", "https://www.bilibili.com")
        .header("Accept", "application/json, text/plain, */*")
        .send()
        .map_err(|e| format!("B 站搜索请求失败: {e}"))?
        .json()
        .map_err(|e| format!("B 站搜索返回异常: {e}"))?;
    let code = v.get("code").and_then(|c| c.as_i64()).unwrap_or(-1);
    if code != 0 {
        let msg = v.get("message").and_then(|m| m.as_str()).unwrap_or("未知错误");
        return Err(format!("B 站搜索被拒绝（code {code}: {msg}），可稍后重试或手动粘贴视频链接"));
    }
    let arr = v
        .pointer("/data/result")
        .and_then(|r| r.as_array())
        .cloned()
        .unwrap_or_default();
    let mut out = Vec::new();
    for item in arr {
        if item.get("type").and_then(|t| t.as_str()) != Some("video") {
            continue;
        }
        let bvid = match item.get("bvid").and_then(|b| b.as_str()) {
            Some(b) if !b.is_empty() => b.to_string(),
            _ => continue,
        };
        let title = strip_html(item.get("title").and_then(|t| t.as_str()).unwrap_or("未命名视频"));
        let author = item.get("author").and_then(|a| a.as_str()).map(|s| s.to_string());
        let description = item
            .get("description")
            .and_then(|d| d.as_str())
            .map(|s| strip_html(s))
            .filter(|s| !s.is_empty());
        let duration = item
            .get("duration")
            .and_then(|d| d.as_str())
            .and_then(parse_duration);
        let play = item
            .get("play")
            .and_then(|p| p.as_i64().or_else(|| p.as_str().and_then(|s| s.parse().ok())));
        let cover = normalize_cover(item.get("pic").and_then(|p| p.as_str()));
        let score = score_candidate(query, &title, description.as_deref().unwrap_or(""), play, duration);
        out.push(VideoCandidate {
            platform: "bilibili".to_string(),
            platform_video_id: bvid.clone(),
            title,
            author,
            duration_sec: duration,
            url: format!("https://www.bilibili.com/video/{bvid}"),
            cover,
            description,
            play_count: play,
            score,
            resolved: true,
            note: None,
        });
    }
    out.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    Ok(out)
}

fn bilibili_view(client: &reqwest::blocking::Client, query: &str) -> Result<VideoCandidate, String> {
    let v: Value = client
        .get(query)
        .header("Referer", "https://www.bilibili.com/")
        .send()
        .map_err(|e| format!("请求失败: {e}"))?
        .json()
        .map_err(|e| format!("返回格式异常: {e}"))?;
    let code = v.get("code").and_then(|c| c.as_i64()).unwrap_or(-1);
    if code != 0 {
        let msg = v.get("message").and_then(|m| m.as_str()).unwrap_or("未知错误");
        return Err(format!("B 站接口返回错误（{code}: {msg}）"));
    }
    let data = v.get("data").ok_or_else(|| "B 站返回缺少 data".to_string())?;
    let bvid = data.get("bvid").and_then(|b| b.as_str()).unwrap_or("").to_string();
    let aid = data.get("aid").and_then(|a| a.as_i64()).unwrap_or(0);
    let title = data.get("title").and_then(|t| t.as_str()).unwrap_or("B站视频").to_string();
    let author = data.pointer("/owner/name").and_then(|a| a.as_str()).map(|s| s.to_string());
    let duration = data.get("duration").and_then(|d| d.as_i64());
    let desc = data.get("desc").and_then(|d| d.as_str()).map(|s| s.to_string()).filter(|s| !s.is_empty());
    let cover = normalize_cover(data.get("pic").and_then(|p| p.as_str()));
    let play = data.pointer("/stat/view").and_then(|p| p.as_i64());
    let video_id = if !bvid.is_empty() {
        bvid.clone()
    } else {
        format!("av{aid}")
    };
    let url = if !bvid.is_empty() {
        format!("https://www.bilibili.com/video/{bvid}")
    } else {
        format!("https://www.bilibili.com/video/av{aid}")
    };
    Ok(VideoCandidate {
        platform: "bilibili".to_string(),
        platform_video_id: video_id,
        title,
        author,
        duration_sec: duration,
        url,
        cover,
        description: desc,
        play_count: play,
        score: 0.0,
        resolved: true,
        note: None,
    })
}

/// 解析手动粘贴的 B 站链接 / BV 号 / 通用链接
pub fn resolve_video_input(client: &reqwest::blocking::Client, input: &str) -> Result<VideoCandidate, String> {
    let input = input.trim();
    if input.is_empty() {
        return Err("请输入视频链接或 BV 号".to_string());
    }
    if let Some(m) = RE_BV.find(input) {
        let bvid = m.as_str().to_string();
        let url = format!("https://www.bilibili.com/video/{bvid}");
        match bilibili_view(client, &format!("https://api.bilibili.com/x/web-interface/view?bvid={bvid}")) {
            Ok(c) => return Ok(c),
            Err(e) => {
                return Ok(VideoCandidate {
                    platform: "bilibili".to_string(),
                    platform_video_id: bvid.clone(),
                    title: format!("B站视频 {bvid}"),
                    author: None,
                    duration_sec: None,
                    url,
                    cover: None,
                    description: None,
                    play_count: None,
                    score: 0.0,
                    resolved: false,
                    note: Some(format!("未能获取视频信息（{e}），已按 BV 号保存，可绑定后继续使用")),
                });
            }
        }
    }
    if let Some(caps) = RE_AV.captures(input) {
        let aid = caps.get(1).map(|m| m.as_str()).unwrap_or("").to_string();
        let url = format!("https://www.bilibili.com/video/av{aid}");
        match bilibili_view(client, &format!("https://api.bilibili.com/x/web-interface/view?aid={aid}")) {
            Ok(c) => return Ok(c),
            Err(e) => {
                return Ok(VideoCandidate {
                    platform: "bilibili".to_string(),
                    platform_video_id: format!("av{aid}"),
                    title: format!("B站视频 av{aid}"),
                    author: None,
                    duration_sec: None,
                    url,
                    cover: None,
                    description: None,
                    play_count: None,
                    score: 0.0,
                    resolved: false,
                    note: Some(format!("未能获取视频信息（{e}），已按 AV 号保存")),
                });
            }
        }
    }
    if input.starts_with("http://") || input.starts_with("https://") {
        return Ok(VideoCandidate {
            platform: "link".to_string(),
            platform_video_id: input.to_string(),
            title: input.to_string(),
            author: None,
            duration_sec: None,
            url: input.to_string(),
            cover: None,
            description: None,
            play_count: None,
            score: 0.0,
            resolved: false,
            note: Some("未识别的视频平台，已按普通链接保存".to_string()),
        });
    }
    Err("未识别到 B 站视频链接或 BV 号，请粘贴形如 https://www.bilibili.com/video/BV1xx411c7mD 的链接".to_string())
}

pub trait VideoProvider {
    fn name(&self) -> &'static str;
    fn search(&self, client: &reqwest::blocking::Client, query: &str) -> Result<Vec<VideoCandidate>, String>;
}

pub struct BilibiliProvider;

impl VideoProvider for BilibiliProvider {
    fn name(&self) -> &'static str {
        "bilibili"
    }
    fn search(&self, client: &reqwest::blocking::Client, query: &str) -> Result<Vec<VideoCandidate>, String> {
        bilibili_search(client, query, 8)
    }
}

pub fn providers() -> Vec<Box<dyn VideoProvider>> {
    vec![Box::new(BilibiliProvider)]
}

fn upsert_video(conn: &Connection, c: &VideoCandidate) -> Result<i64, String> {
    let now = now_ts();
    conn.execute(
        "INSERT INTO videos (platform, platform_video_id, title, author, duration_sec, url, cover, description, play_count, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
         ON CONFLICT(platform, platform_video_id) DO UPDATE SET
           title = excluded.title,
           author = COALESCE(excluded.author, videos.author),
           duration_sec = COALESCE(excluded.duration_sec, videos.duration_sec),
           url = excluded.url,
           cover = COALESCE(excluded.cover, videos.cover),
           description = COALESCE(excluded.description, videos.description),
           play_count = COALESCE(excluded.play_count, videos.play_count)",
        params![
            c.platform,
            c.platform_video_id,
            c.title,
            c.author,
            c.duration_sec,
            c.url,
            c.cover,
            c.description,
            c.play_count,
            now
        ],
    )
    .map_err(|e| format!("保存视频失败: {e}"))?;
    conn.query_row(
        "SELECT id FROM videos WHERE platform = ?1 AND platform_video_id = ?2",
        params![c.platform, c.platform_video_id],
        |r| r.get(0),
    )
    .map_err(|e| e.to_string())
}

fn row_to_video(r: &rusqlite::Row) -> rusqlite::Result<Video> {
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
}

pub fn list_chapter_videos(conn: &Connection, chapter_id: i64) -> Result<Vec<ChapterVideo>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT v.id, v.platform, v.platform_video_id, v.title, v.author, v.duration_sec, v.url, v.cover, v.description, v.play_count,
                    cv.state, cv.match_score
             FROM chapter_videos cv JOIN videos v ON v.id = cv.video_id
             WHERE cv.chapter_id = ?1 AND cv.state <> 'blocked'
             ORDER BY CASE cv.state WHEN 'bound' THEN 0 WHEN 'candidate' THEN 1 ELSE 2 END, cv.match_score DESC, v.id ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![chapter_id], |r| {
            Ok(ChapterVideo {
                video: row_to_video(r)?,
                state: r.get(10)?,
                match_score: r.get(11)?,
            })
        })
        .map_err(|e| e.to_string())?;
    Ok(rows.filter_map(|r| r.ok()).collect())
}

fn build_queries(conn: &Connection, chapter_id: i64, query: Option<&str>) -> Result<Vec<String>, String> {
    if let Some(q) = query {
        let q = q.trim();
        if !q.is_empty() {
            return Ok(vec![q.to_string()]);
        }
    }
    let mut queries: Vec<String> = Vec::new();
    let mut stmt = conn
        .prepare(
            "SELECT k.term, COUNT(*) AS c
             FROM knowledge_point_occurrences o JOIN knowledge_points k ON k.id = o.knowledge_point_id
             WHERE o.chapter_id = ?1
             GROUP BY k.id ORDER BY c DESC, k.id ASC LIMIT 2",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![chapter_id], |r| Ok(r.get::<_, String>(0)?))
        .map_err(|e| e.to_string())?;
    for t in rows.flatten() {
        if !queries.contains(&t) {
            queries.push(t);
        }
    }
    if queries.is_empty() {
        let title: Option<String> = conn
            .query_row("SELECT title FROM chapters WHERE id = ?1", params![chapter_id], |r| r.get(0))
            .optional()
            .map_err(|e| e.to_string())?;
        if let Some(t) = title {
            queries.push(t);
        }
    }
    queries.truncate(2);
    Ok(queries)
}

pub fn search_videos_for_chapter(
    conn: &Connection,
    client: &reqwest::blocking::Client,
    chapter_id: i64,
    query: Option<&str>,
) -> Result<VideoSearchResult, String> {
    let queries = build_queries(conn, chapter_id, query)?;
    if queries.is_empty() {
        return Err("当前章节没有可用于搜索的知识点，请先输入关键词".to_string());
    }
    let plist = providers();
    let mut errors: Vec<String> = Vec::new();
    let mut merged: Vec<VideoCandidate> = Vec::new();
    for q in &queries {
        for p in &plist {
            match p.search(client, q) {
                Ok(list) => {
                    for c in list {
                        if let Some(existing) = merged
                            .iter_mut()
                            .find(|m| m.platform == c.platform && m.platform_video_id == c.platform_video_id)
                        {
                            if c.score > existing.score {
                                existing.score = c.score;
                            }
                        } else {
                            merged.push(c);
                        }
                    }
                }
                Err(e) => {
                    if !errors.contains(&e) {
                        errors.push(e);
                    }
                }
            }
        }
    }
    if merged.is_empty() && !errors.is_empty() {
        return Err(errors.join("；"));
    }
    merged.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    merged.truncate(12);
    for c in &merged {
        let vid = upsert_video(conn, c)?;
        conn.execute(
            "INSERT INTO chapter_videos (chapter_id, video_id, match_score, state, created_at)
             VALUES (?1, ?2, ?3, 'candidate', ?4)
             ON CONFLICT(chapter_id, video_id) DO UPDATE SET match_score = excluded.match_score
             WHERE chapter_videos.state = 'candidate'",
            params![chapter_id, vid, c.score, now_ts()],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(VideoSearchResult {
        queries,
        candidates: merged,
        provider: "bilibili".to_string(),
        errors,
    })
}

pub fn bind_video(conn: &Connection, chapter_id: i64, candidate: &VideoCandidate) -> Result<ChapterVideo, String> {
    let vid = upsert_video(conn, candidate)?;
    conn.execute(
        "INSERT INTO chapter_videos (chapter_id, video_id, match_score, state, created_at)
         VALUES (?1, ?2, ?3, 'bound', ?4)
         ON CONFLICT(chapter_id, video_id) DO UPDATE SET state = 'bound', match_score = excluded.match_score",
        params![chapter_id, vid, candidate.score, now_ts()],
    )
    .map_err(|e| format!("绑定视频失败: {e}"))?;
    let listed = list_chapter_videos(conn, chapter_id)?;
    listed
        .into_iter()
        .find(|cv| cv.video.id == vid)
        .ok_or_else(|| "绑定后未找到视频".to_string())
}

pub fn set_video_state(conn: &Connection, chapter_id: i64, video_id: i64, state: &str) -> Result<(), String> {
    if !["candidate", "bound", "blocked"].contains(&state) {
        return Err("未知的视频状态".to_string());
    }
    let n = conn
        .execute(
            "UPDATE chapter_videos SET state = ?1 WHERE chapter_id = ?2 AND video_id = ?3",
            params![state, chapter_id, video_id],
        )
        .map_err(|e| e.to_string())?;
    if n == 0 {
        return Err("章节未关联该视频".to_string());
    }
    Ok(())
}

pub fn remove_chapter_video(conn: &Connection, chapter_id: i64, video_id: i64) -> Result<(), String> {
    conn.execute(
        "DELETE FROM chapter_videos WHERE chapter_id = ?1 AND video_id = ?2",
        params![chapter_id, video_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_wbi_sign_stable_keys() {
        let params: BTreeMap<String, String> =
            [("keyword".to_string(), "Rust 所有权".to_string())].into_iter().collect();
        let (q, rid) = wbi_sign(&params, "7cd084941338484aae1ad9425b84077c", "4932caff0ff746eab6f01bf08b70ac45");
        assert!(q.contains("keyword="));
        assert_eq!(rid.len(), 32);
    }

    #[test]
    fn test_parse_duration() {
        assert_eq!(parse_duration("12:34"), Some(754));
        assert_eq!(parse_duration("1:02:03"), Some(3723));
        assert_eq!(parse_duration("abc"), None);
    }

    #[test]
    fn test_strip_html() {
        assert_eq!(strip_html("<em class=\"keyword\">Rust</em> &amp; 所有权"), "Rust & 所有权");
    }
}
