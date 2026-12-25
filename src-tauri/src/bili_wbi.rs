use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use md5::{Digest, Md5};
use serde_json::Value;

use crate::models::{AppState, BiliPage, BiliVideoPages};
use crate::proxy::DEFAULT_USER_AGENT;
use crate::resolver::{get_bilibili_cookie_header, normalize_cover};

// Exact mixin permutation table from BiliSail packages/bili_api/lib/src/wbi.dart
const MIXIN_KEY_ENC_TAB: [usize; 64] = [
    46, 47, 18, 2, 53, 8, 23, 32, 15, 50, 10, 31, 58, 3, 45, 35,
    27, 43, 5, 49, 33, 9, 42, 19, 29, 28, 14, 39, 12, 38, 41, 13,
    37, 48, 7, 16, 24, 55, 40, 61, 26, 17, 0, 1, 60, 51, 30, 4,
    22, 25, 54, 21, 56, 59, 6, 63, 57, 62, 11, 36, 20, 34, 44, 52,
];

fn extract_stem(url: &str) -> String {
    let last = url.rsplit('/').next().unwrap_or(url);
    last.split('.').next().unwrap_or(last).to_string()
}

fn build_mixin_key(img_url: &str, sub_url: &str) -> Option<String> {
    let combined = format!("{}{}", extract_stem(img_url), extract_stem(sub_url));
    let bytes = combined.as_bytes();
    if bytes.len() < 64 {
        return None;
    }
    let key: String = MIXIN_KEY_ENC_TAB
        .iter()
        .map(|&i| bytes[i] as char)
        .take(32)
        .collect();
    Some(key)
}

pub async fn get_wbi_mixin_key(state: &AppState) -> Result<String, String> {
    {
        let guard = state.wbi_key_cache.read().await;
        if let Some((key, at)) = guard.as_ref() {
            if at.elapsed() < Duration::from_secs(3600) {
                return Ok(key.clone());
            }
        }
    }

    let cookie = get_bilibili_cookie_header(state).await;
    let mut req = state
        .bili_client
        .get("https://api.bilibili.com/x/web-interface/nav")
        .header("Referer", "https://www.bilibili.com/")
        .header("User-Agent", DEFAULT_USER_AGENT);
    if !cookie.is_empty() {
        req = req.header("Cookie", cookie);
    }

    let json: Value = req
        .send()
        .await
        .map_err(|e| format!("获取 WBI 签名密钥失败：{}", e))?
        .json()
        .await
        .map_err(|e| format!("解析 WBI 密钥响应失败：{}", e))?;

    let wbi = json
        .get("data")
        .and_then(|d| d.get("wbi_img"))
        .ok_or_else(|| "缺少 wbi_img 字段".to_string())?;
    let img_url = wbi.get("img_url").and_then(|v| v.as_str()).unwrap_or("");
    let sub_url = wbi.get("sub_url").and_then(|v| v.as_str()).unwrap_or("");
    let key = build_mixin_key(img_url, sub_url)
        .ok_or_else(|| "构建 WBI mixin key 失败".to_string())?;

    *state.wbi_key_cache.write().await = Some((key.clone(), Instant::now()));
    Ok(key)
}

pub fn sign_wbi_query(mut params: Vec<(&str, String)>, mixin_key: &str) -> String {
    let wts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        .to_string();
    params.push(("wts", wts));
    params.sort_by(|a, b| a.0.cmp(b.0));

    let query: String = params
        .iter()
        .map(|(k, v)| {
            let filtered: String = v
                .chars()
                .filter(|c| !matches!(c, '!' | '\'' | '(' | ')' | '*'))
                .collect();
            let ek: String = url::form_urlencoded::byte_serialize(k.as_bytes()).collect();
            let ev: String = url::form_urlencoded::byte_serialize(filtered.as_bytes()).collect();
            format!("{}={}", ek, ev)
        })
        .collect::<Vec<_>>()
        .join("&");

    let mut hasher = Md5::new();
    hasher.update(format!("{}{}", query, mixin_key).as_bytes());
    let w_rid = format!("{:x}", hasher.finalize());

    format!("{}&w_rid={}", query, w_rid)
}

pub async fn get_bili_view_detail(state: &AppState, bvid: &str) -> Result<BiliVideoPages, String> {
    let cookie = get_bilibili_cookie_header(state).await;
    let url = format!("https://api.bilibili.com/x/web-interface/view?bvid={}", bvid);
    let mut req = state
        .bili_client
        .get(&url)
        .header("Referer", "https://www.bilibili.com/")
        .header("User-Agent", DEFAULT_USER_AGENT);
    if !cookie.is_empty() {
        req = req.header("Cookie", cookie);
    }

    let json: Value = req
        .send()
        .await
        .map_err(|e| format!("获取 B站视频分集信息失败：{}", e))?
        .json()
        .await
        .map_err(|e| format!("解析 B站分集响应失败：{}", e))?;

    if json.get("code").and_then(|v| v.as_i64()) != Some(0) {
        return Err(json
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("获取 B站视频信息失败")
            .to_string());
    }

    let data = json.get("data").ok_or("缺少 data 字段")?;
    let aid = data.get("aid").and_then(|v| v.as_i64()).unwrap_or(0);
    let title = data
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or(bvid)
        .to_string();
    let artist = data
        .get("owner")
        .and_then(|o| o.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or("B站UP主")
        .to_string();
    let cover = normalize_cover(data.get("pic").and_then(|v| v.as_str()));

    let pages = data
        .get("pages")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|p| {
                    let cid = p.get("cid")?.as_i64()?;
                    let page = p.get("page").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
                    let part = p
                        .get("part")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or(&title)
                        .to_string();
                    let duration = p.get("duration").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    Some(BiliPage {
                        page,
                        cid,
                        part,
                        duration,
                    })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    Ok(BiliVideoPages {
        bvid: bvid.to_string(),
        aid,
        title,
        artist,
        cover,
        pages,
    })
}

fn is_pcdn_url(raw: &str) -> bool {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("mcdn.bilivideo")
        || lower.contains("szbdyd.com")
        || lower.contains("mountaintoys")
    {
        return true;
    }
    if let Ok(parsed) = url::Url::parse(raw) {
        if let Some(port) = parsed.port() {
            if port != 443 && port != 80 {
                return true;
            }
        }
    }
    false
}

fn collect_ordered_audio_urls(item: &Value) -> Vec<String> {
    let mut urls = Vec::new();
    if let Some(u) = item
        .get("baseUrl")
        .or_else(|| item.get("base_url"))
        .and_then(|v| v.as_str())
        .filter(|s| s.starts_with("http"))
    {
        urls.push(u.to_string());
    }
    for key in ["backupUrl", "backup_url"] {
        if let Some(arr) = item.get(key).and_then(|v| v.as_array()) {
            for v in arr {
                if let Some(u) = v.as_str().filter(|s| s.starts_with("http")) {
                    if !urls.iter().any(|x| x == u) {
                        urls.push(u.to_string());
                    }
                }
            }
        }
    }
    // Prefer official non-PCDN CDNs (e.g. bilivideo.com / upos-*) first
    urls.sort_by_key(|u| {
        if is_pcdn_url(u) {
            1
        } else if u.contains("bilivideo.com") || u.contains("upos-") {
            0
        } else {
            0
        }
    });
    urls
}

async fn probe_first_working_url(state: &AppState, candidates: &[String], cookie: &str) -> Option<String> {
    for url in candidates {
        let mut req = state
            .bili_client
            .get(url)
            .header("Referer", "https://www.bilibili.com/")
            .header("Origin", "https://www.bilibili.com")
            .header("User-Agent", DEFAULT_USER_AGENT)
            .header("Accept-Encoding", "identity")
            .header("Range", "bytes=0-4095")
            .timeout(Duration::from_secs(4));
        if !cookie.is_empty() {
            req = req.header("Cookie", cookie);
        }
        if let Ok(resp) = req.send().await {
            let status = resp.status().as_u16();
            if status == 200 || status == 206 {
                return Some(url.clone());
            }
        }
    }
    None
}

/// Strictly fetches audio-only DASH track (zero video stream downloaded),
/// mirroring BiliSail + Jmiao11/bili-music (priority AAC + non-PCDN probe).
pub async fn fetch_bili_dash_audio(
    state: &AppState,
    bvid: &str,
    cid_opt: Option<i64>,
) -> Result<(String, i64, Option<i64>), String> {
    let (aid, cid) = if let Some(c) = cid_opt.filter(|&v| v > 0) {
        (None, c)
    } else {
        let detail = get_bili_view_detail(state, bvid).await?;
        let first_cid = detail
            .pages
            .first()
            .map(|p| p.cid)
            .ok_or_else(|| "未找到该视频的有效分集 cid".to_string())?;
        (Some(detail.aid), first_cid)
    };

    let mixin_key = get_wbi_mixin_key(state).await?;
    let query = sign_wbi_query(
        vec![
            ("bvid", bvid.to_string()),
            ("cid", cid.to_string()),
            ("fnval", "4048".to_string()),
            ("fnver", "0".to_string()),
            ("fourk", "1".to_string()),
        ],
        &mixin_key,
    );
    let url = format!("https://api.bilibili.com/x/player/wbi/playurl?{}", query);
    let cookie = get_bilibili_cookie_header(state).await;

    let mut req = state
        .bili_client
        .get(&url)
        .header("Referer", "https://www.bilibili.com/")
        .header("Origin", "https://www.bilibili.com")
        .header("User-Agent", DEFAULT_USER_AGENT);
    if !cookie.is_empty() {
        req = req.header("Cookie", cookie.clone());
    }

    let json: Value = req
        .send()
        .await
        .map_err(|e| format!("请求 B站纯音频流失败：{}", e))?
        .json()
        .await
        .map_err(|e| format!("解析 B站音频流响应失败：{}", e))?;

    if json.get("code").and_then(|v| v.as_i64()) != Some(0) {
        return Err(json
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("B站 playurl 返回错误")
            .to_string());
    }

    let dash = json
        .get("data")
        .and_then(|d| d.get("dash"))
        .ok_or_else(|| "响应不包含 DASH 纯音频轨".to_string())?;

    let mut audio_tracks: Vec<(u64, Vec<String>)> = Vec::new();
    if let Some(arr) = dash.get("audio").and_then(|v| v.as_array()) {
        for item in arr {
            let bw = item.get("bandwidth").and_then(|v| v.as_u64()).unwrap_or(0);
            let id = item.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            let boost = match id {
                30280 => 3_000_000,
                30232 => 2_000_000,
                30216 => 1_000_000,
                _ => 0,
            };
            let urls = collect_ordered_audio_urls(item);
            if !urls.is_empty() {
                audio_tracks.push((bw + boost, urls));
            }
        }
    }

    if audio_tracks.is_empty() {
        if let Some(flac) = dash.get("flac").and_then(|f| f.get("audio")) {
            let urls = collect_ordered_audio_urls(flac);
            if !urls.is_empty() {
                audio_tracks.push((1, urls));
            }
        }
    }

    audio_tracks.sort_by(|a, b| b.0.cmp(&a.0));
    let mut all_candidates = Vec::new();
    for (_, urls) in audio_tracks {
        for u in urls {
            if !all_candidates.iter().any(|x| x == &u) {
                all_candidates.push(u);
            }
        }
    }

    if all_candidates.is_empty() {
        return Err("未提取到 B站 DASH 纯音频直链".to_string());
    }

    let best_url = probe_first_working_url(state, &all_candidates, &cookie)
        .await
        .unwrap_or_else(|| all_candidates[0].clone());

    Ok((best_url, cid, aid))
}

pub struct BiliSubtitleTrack {
    pub label: String,
    pub lrc: String,
    pub is_ai: bool,
}

pub struct BiliPlayerMeta {
    pub subtitles: Vec<BiliSubtitleTrack>,
    pub bgm_title: Option<String>,
    pub view_points: Vec<(f64, String)>,
}

/// Fetches all Bilibili subtitle tracks (human & AI), official BGM title, and chapter view_points
/// for a specific aid+cid in a single WBI-signed /x/player/wbi/v2 request (mirroring BiliSail).
pub async fn fetch_bili_player_meta(
    state: &AppState,
    bvid: &str,
    aid_opt: Option<i64>,
    cid_opt: Option<i64>,
) -> Result<BiliPlayerMeta, String> {
    let (aid, cid) = match (aid_opt, cid_opt) {
        (Some(a), Some(c)) if a > 0 && c > 0 => (a, c),
        _ => {
            let detail = get_bili_view_detail(state, bvid).await?;
            let cid_val = cid_opt
                .filter(|&v| v > 0)
                .or_else(|| detail.pages.first().map(|p| p.cid))
                .ok_or_else(|| "缺少 cid".to_string())?;
            (detail.aid, cid_val)
        }
    };

    let mixin_key = get_wbi_mixin_key(state).await?;
    let query = sign_wbi_query(
        vec![("aid", aid.to_string()), ("cid", cid.to_string())],
        &mixin_key,
    );
    let url = format!("https://api.bilibili.com/x/player/wbi/v2?{}", query);
    let cookie = get_bilibili_cookie_header(state).await;

    let mut req = state
        .bili_client
        .get(&url)
        .header("Referer", "https://www.bilibili.com/")
        .header("User-Agent", DEFAULT_USER_AGENT);
    if !cookie.is_empty() {
        req = req.header("Cookie", cookie);
    }

    let pjson: Value = req
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;

    let data = pjson.get("data");

    // 1. Official BGM title (strip leading "发现" wrapper such as "发现《晴天》")
    let bgm_title = data
        .and_then(|d| d.get("bgm_info"))
        .and_then(|b| b.get("music_title"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .map(|s| s.strip_prefix("发现").unwrap_or(s).trim().to_string())
        .filter(|s| !s.is_empty());

    // 2. Chapter view_points (valuable for long Bilibili music compilations)
    let view_points = data
        .and_then(|d| d.get("view_points"))
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|vp| {
                    let from = vp.get("from").and_then(|v| v.as_f64())?;
                    let content = vp
                        .get("content")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())?
                        .to_string();
                    Some((from.max(0.0), content))
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    // 3. All subtitle tracks (human Chinese -> AI Chinese -> other human -> other AI)
    let mut subtitles = Vec::new();
    if let Some(subs) = data
        .and_then(|d| d.get("subtitle"))
        .and_then(|s| s.get("subtitles"))
        .and_then(|a| a.as_array())
    {
        let mut ranked: Vec<(u8, bool, String, String)> = subs
            .iter()
            .filter_map(|s| {
                let raw_url = s
                    .get("subtitle_url")
                    .and_then(|v| v.as_str())
                    .filter(|u| !u.trim().is_empty())?;
                let sub_url = if raw_url.starts_with("//") {
                    format!("https:{}", raw_url)
                } else {
                    raw_url.to_string()
                };
                let lan = s
                    .get("lan")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_lowercase();
                let sub_type = s.get("type").and_then(|v| v.as_i64()).unwrap_or(0);
                let is_ai = sub_type == 1 || lan.starts_with("ai-");
                let is_zh = lan.contains("zh") || lan.contains("cn");
                let rank = match (is_ai, is_zh) {
                    (false, true) => 0,
                    (true, true) => 1,
                    (false, false) => 2,
                    (true, false) => 3,
                };
                let lan_doc = s
                    .get("lan_doc")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|x| !x.is_empty())
                    .unwrap_or(if is_zh { "中文" } else { "字幕" });
                let label = if is_ai && !lan_doc.to_uppercase().contains("AI") {
                    format!("AI {}", lan_doc)
                } else {
                    lan_doc.to_string()
                };
                Some((rank, is_ai, label, sub_url))
            })
            .collect();
        ranked.sort_by_key(|(rank, _, _, _)| *rank);

        for (_, is_ai, label, sub_url) in ranked.into_iter().take(3) {
            let Ok(resp) = state
                .bili_client
                .get(&sub_url)
                .header("Referer", "https://www.bilibili.com/")
                .header("User-Agent", DEFAULT_USER_AGENT)
                .send()
                .await
            else {
                continue;
            };
            let Ok(sub_json) = resp.json::<Value>().await else {
                continue;
            };
            let Some(body) = sub_json.get("body").and_then(|b| b.as_array()) else {
                continue;
            };
            let mut lines = Vec::with_capacity(body.len());
            for item in body {
                let from = item.get("from").and_then(|v| v.as_f64()).unwrap_or(0.0);
                let content = item
                    .get("content")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .replace('\n', " ")
                    .trim()
                    .to_string();
                if !content.is_empty() {
                    let total_ms = (from.max(0.0) * 1000.0).round() as u64;
                    let m = total_ms / 60_000;
                    let s = (total_ms % 60_000) / 1000;
                    let cs = (total_ms % 1000) / 10;
                    lines.push(format!("[{:02}:{:02}.{:02}]{}", m, s, cs, content));
                }
            }
            if lines.len() >= 4 {
                subtitles.push(BiliSubtitleTrack {
                    label,
                    lrc: lines.join("\n"),
                    is_ai,
                });
            }
        }
    }

    Ok(BiliPlayerMeta {
        subtitles,
        bgm_title,
        view_points,
    })
}
