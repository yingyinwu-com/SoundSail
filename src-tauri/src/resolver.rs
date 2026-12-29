use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use regex::Regex;
use serde_json::Value;
use tokio::process::Command;

use crate::bili_wbi;
use crate::models::{
    AppSettings, AppState, AudioSource, CachedAudio, ResolvedStream, SearchResultPage, Track,
};
use crate::proxy::DEFAULT_USER_AGENT;
use crate::storage;
use crate::yt_innertube;
use crate::ytdlp_config;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn yt_dlp_command(bin: &str) -> Command {
    let mut cmd = Command::new(bin.trim());
    #[cfg(target_os = "windows")]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

pub fn apply_youtube_auth_and_proxy(
    cmd: &mut Command,
    state: &AppState,
    settings: &AppSettings,
    allow_browser_cookie: bool,
) {
    let proxy = settings.youtube_proxy.trim();
    if !proxy.is_empty() {
        cmd.args(["--proxy", proxy]);
    }

    let cookie_file = storage::youtube_cookies_file(&state.data_dir);
    if let Ok(meta) = std::fs::metadata(&cookie_file) {
        if meta.is_file() && meta.len() > 0 {
            cmd.args(["--cookies", &cookie_file.to_string_lossy()]);
            return;
        }
    }

    if allow_browser_cookie {
        let browser = settings.youtube_browser_cookies.trim();
        if !browser.is_empty() {
            cmd.args(["--cookies-from-browser", browser]);
        }
    }
}

pub fn apply_bilibili_headers(cmd: &mut Command, settings: &AppSettings) {
    cmd.args([
        "--add-header",
        "Referer: https://www.bilibili.com",
        "--add-header",
        &format!("User-Agent: {}", DEFAULT_USER_AGENT),
    ]);
    if !settings.bilibili_cookie.trim().is_empty() {
        cmd.args([
            "--add-header",
            &format!("Cookie: {}", settings.bilibili_cookie.trim()),
        ]);
    }
}

pub async fn check_yt_dlp(state: &AppState, override_path: &str) -> Result<String, String> {
    let (bin, label) = ytdlp_config::resolve_executable(state, Some(override_path)).await?;
    let output = yt_dlp_command(&bin)
        .arg("--version")
        .output()
        .await
        .map_err(|e| format!("无法执行 yt-dlp（{}）：{}", bin, e))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            "yt-dlp 执行失败".to_string()
        } else {
            stderr
        });
    }
    let version = String::from_utf8_lossy(&output.stdout).trim().to_string();
    Ok(format!("{} · {} ({})", label, version, bin))
}

pub async fn update_local_yt_dlp(state: &AppState) -> Result<String, String> {
    let (bin, _) = ytdlp_config::resolve_executable(state, None).await?;
    let proxy = state.settings.read().await.youtube_proxy.trim().to_string();

    let run_update = |use_proxy: bool| {
        let mut cmd = yt_dlp_command(&bin);
        if use_proxy && !proxy.is_empty() {
            cmd.args(["--proxy", &proxy]);
        }
        cmd.arg("-U");
        cmd
    };

    let output = if !proxy.is_empty() {
        match run_update(true).output().await {
            Ok(out) if out.status.success() => out,
            _ => run_update(false)
                .output()
                .await
                .map_err(|e| format!("更新 yt-dlp 失败：{}", e))?,
        }
    } else {
        run_update(false)
            .output()
            .await
            .map_err(|e| format!("更新 yt-dlp 失败：{}", e))?
    };

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if !output.status.success() {
        return Err(if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout
        } else {
            "yt-dlp 在线更新失败".to_string()
        });
    }

    let summary = stdout
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .last()
        .unwrap_or("已检查并更新到最新版本");
    Ok(summary.to_string())
}

pub fn extract_bvid_from_str(input: &str) -> Option<String> {
    let re = Regex::new(r"(?i)(BV[0-9A-Za-z]{10})").ok()?;
    re.captures(input).map(|c| c[1].to_string())
}

pub fn extract_yt_video_id(input: &str) -> Option<String> {
    if let Ok(parsed) = url::Url::parse(input) {
        if let Some(host) = parsed.host_str() {
            let h = host.to_lowercase();
            if h.contains("youtu.be") {
                let id = parsed.path().trim_matches('/');
                if !id.is_empty() {
                    return Some(id.to_string());
                }
            }
            if h.contains("youtube.com") {
                if let Some((_, v)) = parsed.query_pairs().find(|(k, _)| k == "v") {
                    if !v.is_empty() {
                        return Some(v.to_string());
                    }
                }
                let segs: Vec<&str> = parsed.path().split('/').filter(|s| !s.is_empty()).collect();
                if segs.len() >= 2 && matches!(segs[0], "shorts" | "embed" | "live") {
                    return Some(segs[1].to_string());
                }
            }
        }
    }
    if let Some(rest) = input.strip_prefix("yt:") {
        if !rest.is_empty() {
            return Some(rest.to_string());
        }
    }
    None
}

enum InputTarget {
    Url { url: String, source: AudioSource, bvid: Option<String> },
    Search { keyword: String, source: AudioSource },
}

fn parse_input_target(raw: &str, default_source: &AudioSource) -> InputTarget {
    let input = raw.trim();
    let lower = input.to_lowercase();

    let bv_re = Regex::new(r"^(?i)(BV[0-9A-Za-z]{10})$").unwrap();
    if let Some(cap) = bv_re.captures(input) {
        let bvid = cap[1].to_string();
        return InputTarget::Url {
            url: format!("https://www.bilibili.com/video/{}", bvid),
            source: AudioSource::Bilibili,
            bvid: Some(bvid),
        };
    }

    let av_re = Regex::new(r"^(?i)av(\d+)$").unwrap();
    if let Some(cap) = av_re.captures(input) {
        return InputTarget::Url {
            url: format!("https://www.bilibili.com/video/av{}", &cap[1]),
            source: AudioSource::Bilibili,
            bvid: None,
        };
    }

    if lower.starts_with("http://") || lower.starts_with("https://") {
        if lower.contains("bilibili.com") || lower.contains("b23.tv") {
            let bvid = extract_bvid_from_str(input);
            return InputTarget::Url {
                url: input.to_string(),
                source: AudioSource::Bilibili,
                bvid,
            };
        }
        if lower.contains("youtube.com")
            || lower.contains("youtu.be")
            || lower.contains("music.youtube.com")
        {
            return InputTarget::Url {
                url: input.to_string(),
                source: AudioSource::Youtube,
                bvid: None,
            };
        }
    }

    InputTarget::Search {
        keyword: input.to_string(),
        source: default_source.clone(),
    }
}

async fn fetch_guest_buvid(state: &AppState) -> String {
    if let Some(cached) = state.bili_buvid.read().await.clone() {
        return cached;
    }

    // Official Bilibili guest identity endpoint (stable buvid3 + buvid4, mirrors Jmiao11/bili-music)
    if let Ok(resp) = state
        .bili_client
        .get("https://api.bilibili.com/x/frontend/finger/spi")
        .header("Referer", "https://www.bilibili.com/")
        .header("User-Agent", DEFAULT_USER_AGENT)
        .send()
        .await
    {
        if let Ok(json) = resp.json::<Value>().await {
            let b3 = json
                .get("data")
                .and_then(|d| d.get("b_3"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let b4 = json
                .get("data")
                .and_then(|d| d.get("b_4"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if !b3.is_empty() {
                let joined = if b4.is_empty() {
                    format!("buvid3={}", b3)
                } else {
                    format!("buvid3={}; buvid4={}", b3, b4)
                };
                *state.bili_buvid.write().await = Some(joined.clone());
                return joined;
            }
        }
    }

    String::new()
}

pub async fn get_bilibili_cookie_header(state: &AppState) -> String {
    let user_cookie = state.settings.read().await.bilibili_cookie.trim().to_string();
    if !user_cookie.is_empty() {
        // 扫码登录可能不含 buvid3，缺失时自动补全以降低 412 风控概率
        if user_cookie.contains("buvid3=") {
            return user_cookie;
        }
        let buvid = fetch_guest_buvid(state).await;
        return if buvid.is_empty() {
            user_cookie
        } else {
            format!("{}; {}", user_cookie.trim_end_matches(';'), buvid)
        };
    }

    fetch_guest_buvid(state).await
}

pub async fn search_tracks(
    state: Arc<AppState>,
    query: String,
    default_source: AudioSource,
) -> Result<Vec<Track>, String> {
    if query.trim().is_empty() {
        return Ok(Vec::new());
    }
    match parse_input_target(&query, &default_source) {
        InputTarget::Url { url, source, bvid } => {
            if let (AudioSource::Bilibili, Some(bvid_val)) = (&source, &bvid) {
                if let Ok(detail) = bili_wbi::get_bili_view_detail(&state, bvid_val).await {
                    let total_pages = detail.pages.len() as u32;
                    if total_pages > 1 {
                        // Return each episode / part directly so user can pick or queue all!
                        return Ok(detail
                            .pages
                            .into_iter()
                            .map(|p| Track {
                                id: format!("bili:{}:p{}", bvid_val, p.page),
                                source: AudioSource::Bilibili,
                                title: p.part,
                                artist: detail.artist.clone(),
                                duration: Some(p.duration),
                                cover: detail.cover.clone(),
                                page_url: format!(
                                    "https://www.bilibili.com/video/{}?p={}",
                                    bvid_val, p.page
                                ),
                                local_lrc_path: None,
                                local_audio_path: None,
                                badge: Some(format!("P{}", p.page)),
                                cid: Some(p.cid),
                                aid: Some(detail.aid),
                                part_index: Some(p.page),
                                page_count: Some(total_pages),
                            })
                            .collect());
                    }
                    let first = detail.pages.first();
                    return Ok(vec![Track {
                        id: format!("bili:{}", bvid_val),
                        source: AudioSource::Bilibili,
                        title: detail.title,
                        artist: detail.artist,
                        duration: first.map(|p| p.duration),
                        cover: detail.cover,
                        page_url: format!("https://www.bilibili.com/video/{}", bvid_val),
                        local_lrc_path: None,
                        local_audio_path: None,
                        badge: None,
                        cid: first.map(|p| p.cid),
                        aid: Some(detail.aid),
                        part_index: Some(1),
                        page_count: Some(1),
                    }]);
                }
            }
            let track = fetch_url_meta_via_ytdlp(&state, &url, &source).await?;
            Ok(vec![track])
        }
        InputTarget::Search { keyword, source } => match source {
            AudioSource::Bilibili => search_bilibili(&state, &keyword).await,
            AudioSource::Youtube => search_youtube(&state, &keyword, 15).await,
        },
    }
}

pub async fn search_tracks_paged(
    state: Arc<AppState>,
    query: String,
    default_source: AudioSource,
    page: u32,
    sort: String,
    duration_filter: String,
) -> Result<SearchResultPage, String> {
    let page = page.max(1);
    let page_size = 20usize;
    if query.trim().is_empty() {
        return Ok(SearchResultPage {
            tracks: Vec::new(),
            page,
            page_size,
            has_more: false,
        });
    }

    match parse_input_target(&query, &default_source) {
        InputTarget::Url { .. } => {
            let tracks = search_tracks(state, query, default_source).await?;
            Ok(SearchResultPage {
                tracks,
                page: 1,
                page_size,
                has_more: false,
            })
        }
        InputTarget::Search { keyword, source } => {
            let (mut tracks, has_more) = match source {
                AudioSource::Bilibili => {
                    let order = match sort.as_str() {
                        "latest" => "pubdate",
                        "popular" => "click",
                        _ => "totalrank",
                    };
                    let raw = search_bilibili_paged(&state, &keyword, page, order).await?;
                    let more = raw.len() >= page_size;
                    (raw, more)
                }
                AudioSource::Youtube => {
                    let sp = match (sort.as_str(), duration_filter.as_str()) {
                        ("latest", _) => Some("CAI%3D"),
                        ("popular", _) => Some("CAM%3D"),
                        (_, "short") => Some("EgIYAQ%3D%3D"),
                        (_, "long") => Some("EgIYAg%3D%3D"),
                        _ => None,
                    };
                    let target_limit = (page as usize) * page_size + 1;
                    let all = match yt_innertube::search_youtube_web_sorted(
                        &state,
                        &keyword,
                        target_limit.min(80),
                        sp,
                    )
                    .await
                    {
                        Ok(t) if !t.is_empty() => t,
                        _ => search_youtube(&state, &keyword, target_limit.min(60)).await?,
                    };
                    let start = ((page as usize) - 1) * page_size;
                    if start >= all.len() {
                        (Vec::new(), false)
                    } else {
                        let end = (start + page_size).min(all.len());
                        let more = all.len() > end;
                        (all[start..end].to_vec(), more)
                    }
                }
            };

            match duration_filter.as_str() {
                "short" => tracks.retain(|t| t.duration.map(|d| d < 240.0).unwrap_or(true)),
                "medium" => {
                    tracks.retain(|t| t.duration.map(|d| (240.0..=1200.0).contains(&d)).unwrap_or(true))
                }
                "long" => tracks.retain(|t| t.duration.map(|d| d > 1200.0).unwrap_or(true)),
                _ => {}
            }

            match sort.as_str() {
                "duration_asc" => tracks.sort_by(|a, b| {
                    a.duration
                        .unwrap_or(f64::MAX)
                        .partial_cmp(&b.duration.unwrap_or(f64::MAX))
                        .unwrap_or(std::cmp::Ordering::Equal)
                }),
                "duration_desc" => tracks.sort_by(|a, b| {
                    b.duration
                        .unwrap_or(0.0)
                        .partial_cmp(&a.duration.unwrap_or(0.0))
                        .unwrap_or(std::cmp::Ordering::Equal)
                }),
                _ => {}
            }

            Ok(SearchResultPage {
                tracks,
                page,
                page_size,
                has_more,
            })
        }
    }
}

pub fn strip_html_tags(input: &str) -> String {
    let re = Regex::new(r"<[^>]+>").unwrap();
    re.replace_all(input, "")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .trim()
        .to_string()
}

pub fn parse_bili_duration(raw: Option<&str>) -> Option<f64> {
    let text = raw?.trim();
    if text.is_empty() {
        return None;
    }
    let parts: Vec<f64> = text.split(':').filter_map(|p| p.parse::<f64>().ok()).collect();
    match parts.len() {
        2 => Some(parts[0] * 60.0 + parts[1]),
        3 => Some(parts[0] * 3600.0 + parts[1] * 60.0 + parts[2]),
        1 => Some(parts[0]),
        _ => None,
    }
}

pub fn normalize_cover(raw: Option<&str>) -> Option<String> {
    let s = raw?.trim();
    if s.is_empty() {
        return None;
    }
    if s.starts_with("//") {
        Some(format!("https:{}", s))
    } else if s.starts_with("http://") || s.starts_with("https://") {
        Some(s.to_string())
    } else {
        None
    }
}

pub async fn search_bilibili(state: &AppState, keyword: &str) -> Result<Vec<Track>, String> {
    search_bilibili_paged(state, keyword, 1, "totalrank").await
}

pub async fn search_bilibili_paged(
    state: &AppState,
    keyword: &str,
    page: u32,
    order: &str,
) -> Result<Vec<Track>, String> {
    let cookie = get_bilibili_cookie_header(state).await;
    let page_str = page.max(1).to_string();

    // 1. 优先使用 WBI 签名搜索接口，避免 B站 412 风控拦截
    let mut wbi_url = String::new();
    if let Ok(mixin_key) = bili_wbi::get_wbi_mixin_key(state).await {
        let query = bili_wbi::sign_wbi_query(
            vec![
                ("search_type", "video".to_string()),
                ("keyword", keyword.to_string()),
                ("page", page_str.clone()),
                ("page_size", "20".to_string()),
                ("order", order.to_string()),
            ],
            &mixin_key,
        );
        wbi_url = format!("https://api.bilibili.com/x/web-interface/wbi/search/type?{}", query);
    }

    let encoded_kw = url::form_urlencoded::byte_serialize(keyword.as_bytes()).collect::<String>();
    let plain_url = format!(
        "https://api.bilibili.com/x/web-interface/search/type?search_type=video&page={}&page_size=20&order={}&keyword={}",
        page_str, order, encoded_kw
    );

    let mut urls = Vec::new();
    if !wbi_url.is_empty() {
        urls.push(wbi_url);
    }
    urls.push(plain_url);

    let mut last_err = String::new();
    let mut json_opt: Option<Value> = None;

    for api_url in urls {
        let mut req = state
            .bili_client
            .get(&api_url)
            .header("Referer", "https://search.bilibili.com/all")
            .header("Origin", "https://search.bilibili.com")
            .header("Accept", "application/json, text/plain, */*")
            .header("Accept-Language", "zh-CN,zh;q=0.9")
            .header("User-Agent", DEFAULT_USER_AGENT);
        if !cookie.is_empty() {
            req = req.header("Cookie", cookie.clone());
        }

        match req.send().await {
            Ok(resp) => {
                let status = resp.status();
                if status.is_success() {
                    if let Ok(j) = resp.json::<Value>().await {
                        if j.get("code").and_then(|v| v.as_i64()) == Some(0) {
                            json_opt = Some(j);
                            break;
                        }
                        last_err = j
                            .get("message")
                            .and_then(|v| v.as_str())
                            .unwrap_or("B站搜索被风控拦截")
                            .to_string();
                    }
                } else {
                    last_err = format!("B站搜索返回状态 {}", status.as_u16());
                }
            }
            Err(e) => {
                last_err = format!("B站搜索请求失败：{}", e);
            }
        }
    }

    let json = match json_opt {
        Some(j) => j,
        None => {
            return Err(format!(
                "{}，请稍后重试或重新登录 B站",
                if last_err.is_empty() {
                    "B站搜索暂时不可用".to_string()
                } else {
                    last_err
                }
            ));
        }
    };

    let items = json
        .get("data")
        .and_then(|d| d.get("result"))
        .and_then(|r| r.as_array())
        .cloned()
        .unwrap_or_default();

    let tracks = items
        .into_iter()
        .filter_map(|item| {
            let bvid = item.get("bvid")?.as_str()?.trim();
            if bvid.is_empty() {
                return None;
            }
            let title = strip_html_tags(item.get("title").and_then(|v| v.as_str()).unwrap_or(bvid));
            let artist = item
                .get("author")
                .and_then(|v| v.as_str())
                .unwrap_or("B站UP主")
                .to_string();
            let duration = parse_bili_duration(item.get("duration").and_then(|v| v.as_str()));
            let cover = normalize_cover(item.get("pic").and_then(|v| v.as_str()));
            let aid = item.get("aid").and_then(|v| v.as_i64());
            Some(Track {
                id: format!("bili:{}", bvid),
                source: AudioSource::Bilibili,
                title,
                artist,
                duration,
                cover,
                page_url: format!("https://www.bilibili.com/video/{}", bvid),
                local_lrc_path: None,
                local_audio_path: None,
                badge: None,
                cid: None,
                aid,
                part_index: None,
                page_count: None,
            })
        })
        .collect();

    Ok(tracks)
}

pub async fn search_youtube(
    state: &AppState,
    keyword: &str,
    limit: usize,
) -> Result<Vec<Track>, String> {
    // 1. Direct YouTube main site InnerTube WEB search (fast, music videos from www.youtube.com)
    if let Ok(tracks) = yt_innertube::search_youtube_web(state, keyword, limit).await {
        if !tracks.is_empty() {
            return Ok(tracks);
        }
    }

    // 2. Fallback to yt-dlp ytsearch
    let settings = state.settings.read().await.clone();
    let (bin, _) = ytdlp_config::resolve_executable(state, Some(&settings.yt_dlp_path)).await?;
    let mut cmd = yt_dlp_command(&bin);
    cmd.args(["--dump-json", "--flat-playlist", "--no-warnings"]);
    apply_youtube_auth_and_proxy(&mut cmd, state, &settings, false);
    cmd.arg(format!("ytsearch{}:{}", limit, keyword));

    let output = cmd
        .output()
        .await
        .map_err(|e| format!("调用 yt-dlp 搜索 YouTube 失败：{}", e))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            "YouTube 搜索失败，请检查网络代理配置".to_string()
        } else {
            stderr
        });
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut tracks = Vec::new();
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(item) = serde_json::from_str::<Value>(trimmed) {
            let vid = item
                .get("id")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            if vid.is_empty() {
                continue;
            }
            let page_url = item
                .get("url")
                .and_then(|v| v.as_str())
                .filter(|u| u.starts_with("http"))
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("https://www.youtube.com/watch?v={}", vid));
            let title = item
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or(vid)
                .to_string();
            let artist = item
                .get("channel")
                .or_else(|| item.get("uploader"))
                .and_then(|v| v.as_str())
                .unwrap_or("YouTube")
                .to_string();
            let duration = item.get("duration").and_then(|v| v.as_f64());
            let cover = item
                .get("thumbnails")
                .and_then(|t| t.as_array())
                .and_then(|arr| arr.last())
                .and_then(|o| o.get("url"))
                .and_then(|v| v.as_str())
                .or_else(|| item.get("thumbnail").and_then(|v| v.as_str()))
                .map(|s| s.to_string());

            tracks.push(Track {
                id: format!("yt:{}", vid),
                source: AudioSource::Youtube,
                title,
                artist,
                duration,
                cover,
                page_url,
                local_lrc_path: None,
                local_audio_path: None,
                badge: None,
                cid: None,
                aid: None,
                part_index: None,
                page_count: None,
            });
        }
    }

    Ok(tracks)
}

async fn fetch_url_meta_via_ytdlp(
    state: &AppState,
    url: &str,
    source: &AudioSource,
) -> Result<Track, String> {
    let settings = state.settings.read().await.clone();
    let (bin, _) = ytdlp_config::resolve_executable(state, Some(&settings.yt_dlp_path)).await?;
    let mut cmd = yt_dlp_command(&bin);
    cmd.args([
        "--dump-single-json",
        "--no-playlist",
        "--skip-download",
        "--no-warnings",
    ]);

    match source {
        AudioSource::Bilibili => apply_bilibili_headers(&mut cmd, &settings),
        AudioSource::Youtube => apply_youtube_auth_and_proxy(&mut cmd, state, &settings, false),
    }

    cmd.arg(url);

    let output = cmd
        .output()
        .await
        .map_err(|e| format!("调用 yt-dlp 解析链接失败：{}", e))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(friendly_yt_error(&stderr, source));
    }

    let item: Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("解析元数据失败：{}", e))?;
    let id_raw = item.get("id").and_then(|v| v.as_str()).unwrap_or("track");
    let prefix = if *source == AudioSource::Bilibili {
        "bili"
    } else {
        "yt"
    };
    let title = item
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or(url)
        .to_string();
    let artist = item
        .get("uploader")
        .or_else(|| item.get("channel"))
        .and_then(|v| v.as_str())
        .unwrap_or(if *source == AudioSource::Bilibili {
            "B站UP主"
        } else {
            "YouTube"
        })
        .to_string();
    let duration = item.get("duration").and_then(|v| v.as_f64());
    let cover = normalize_cover(item.get("thumbnail").and_then(|v| v.as_str()));
    let webpage_url = item
        .get("webpage_url")
        .and_then(|v| v.as_str())
        .unwrap_or(url)
        .to_string();

    Ok(Track {
        id: format!("{}:{}", prefix, id_raw),
        source: source.clone(),
        title,
        artist,
        duration,
        cover,
        page_url: webpage_url,
        local_lrc_path: None,
        local_audio_path: None,
        badge: None,
        cid: None,
        aid: None,
        part_index: None,
        page_count: None,
    })
}

fn friendly_yt_error(stderr: &str, source: &AudioSource) -> String {
    if *source == AudioSource::Youtube {
        let lower = stderr.to_lowercase();
        if lower.contains("could not copy") && lower.contains("cookie") {
            return "读取浏览器 Cookie 数据库被锁定（浏览器正在运行）。已改为推荐「账号 → YouTube 设备码授权登录」，无需关闭浏览器且无锁库问题。"
                .to_string();
        }
        if lower.contains("sign in to confirm")
            || lower.contains("not a bot")
            || lower.contains("login_required")
            || lower.contains("cookies")
        {
            return "当前网络出口触发了 YouTube 人机验证。请点击「账号 → YouTube → 打开官方登录窗」完成登录后再点击「同步窗口登录态」，即可配合 yt-dlp 播放。"
                .to_string();
        }
    }
    if stderr.trim().is_empty() {
        "音频直链解析失败，请检查网络、代理或登录状态".to_string()
    } else {
        stderr.trim().to_string()
    }
}

fn track_cache_key(track: &Track) -> String {
    if let Some(cid) = track.cid {
        format!("{}#cid={}", track.page_url, cid)
    } else {
        track.page_url.clone()
    }
}

fn detect_js_runtime() -> Option<&'static str> {
    for bin in ["deno", "node", "bun"] {
        let mut cmd = std::process::Command::new(bin);
        cmd.arg("--version");
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        if let Ok(out) = cmd.output() {
            if out.status.success() {
                return Some(bin);
            }
        }
    }
    None
}

async fn resolve_via_ytdlp_fallback(
    state: &AppState,
    track: &Track,
    settings: &AppSettings,
    allow_browser_cookie: bool,
) -> Result<(String, Option<String>), String> {
    let (bin, _) = ytdlp_config::resolve_executable(state, Some(&settings.yt_dlp_path)).await?;
    let mut cmd = yt_dlp_command(&bin);

    match track.source {
        AudioSource::Bilibili => {
            cmd.args(["-f", "bestaudio", "--get-url", "--no-playlist", "--no-warnings"]);
            apply_bilibili_headers(&mut cmd, settings);
        }
        AudioSource::Youtube => {
            cmd.args([
                "-f",
                "bestaudio[ext=m4a][protocol^=http][protocol!=m3u8_native]/bestaudio[ext=webm][protocol^=http][protocol!=m3u8_native]/bestaudio[protocol^=http]/bestaudio",
                "--no-playlist",
                "--no-warnings",
                "--print",
                "%(url)s\t%(http_headers.User-Agent)s",
            ]);
            if let Some(js) = detect_js_runtime() {
                cmd.args(["--js-runtimes", js]);
            }
            apply_youtube_auth_and_proxy(&mut cmd, state, settings, allow_browser_cookie);
        }
    }
    cmd.arg(&track.page_url);

    let output = cmd
        .output()
        .await
        .map_err(|e| format!("无法调用 yt-dlp：{}", e))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(stderr);
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let first_line = stdout
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with("http://") || line.starts_with("https://"))
        .ok_or_else(|| "未提取到有效音频直链".to_string())?;

    if track.source == AudioSource::Youtube {
        if let Some((u, ua)) = first_line.split_once('\t') {
            let ua_t = ua.trim();
            let ua_opt = if ua_t.is_empty() || ua_t == "NA" {
                None
            } else {
                Some(ua_t.to_string())
            };
            return Ok((u.trim().to_string(), ua_opt));
        }
    }
    Ok((first_line.to_string(), None))
}

pub async fn resolve_audio(
    state: Arc<AppState>,
    mut track: Track,
    force_refresh: bool,
) -> Result<ResolvedStream, String> {
    // 1. Prefer offline downloaded file if present on disk
    if let Some(local_path) = track.local_audio_path.as_deref() {
        if Path::new(local_path).is_file() {
            let playable_url = state.build_local_stream_url(local_path);
            return Ok(ResolvedStream {
                playable_url,
                direct_url: local_path.to_string(),
                from_cache: true,
                is_local: true,
                expires_in_secs: 0,
                track,
            });
        }
    }
    {
        let dl_guard = state.downloads.read().await;
        if let Some(item) = dl_guard.iter().find(|d| {
            d.track.id == track.id && d.status == "completed" && d.file_path.is_some()
        }) {
            if let Some(fp) = item.file_path.as_deref() {
                if Path::new(fp).is_file() {
                    let playable_url = state.build_local_stream_url(fp);
                    return Ok(ResolvedStream {
                        playable_url,
                        direct_url: fp.to_string(),
                        from_cache: true,
                        is_local: true,
                        expires_in_secs: 0,
                        track,
                    });
                }
            }
        }
    }

    let settings = state.settings.read().await.clone();
    let ttl_secs = settings.cache_ttl_hours.clamp(1, 168) * 3600;
    let ttl = Duration::from_secs(ttl_secs);
    let cache_key = track_cache_key(&track);

    // 2. Check configurable memory cache
    if !force_refresh {
        let mut cache = state.audio_cache.write().await;
        if let Some(entry) = cache.get(&cache_key) {
            let now = Instant::now();
            if entry.expires_at > now {
                let remaining = (entry.expires_at - now).as_secs();
                let playable_url = state.build_proxy_stream_url_by_key(&cache_key);
                return Ok(ResolvedStream {
                    playable_url,
                    direct_url: entry.direct_url.clone(),
                    from_cache: true,
                    is_local: false,
                    expires_in_secs: remaining,
                    track,
                });
            }
            cache.remove(&cache_key);
        }
    }

    // 3. Native pure-audio-only resolution FIRST (zero video download, zero yt-dlp spawn)
    let (direct_url, user_agent) = match track.source {
        AudioSource::Bilibili => {
            if let Some(bvid) = extract_bvid_from_str(&track.page_url)
                .or_else(|| extract_bvid_from_str(&track.id))
            {
                match bili_wbi::fetch_bili_dash_audio(&state, &bvid, track.cid).await {
                    Ok((audio_url, cid, aid)) => {
                        track.cid = Some(cid);
                        if track.aid.is_none() {
                            track.aid = aid;
                        }
                        (audio_url, None)
                    }
                    Err(_) => resolve_via_ytdlp_fallback(&state, &track, &settings, false)
                        .await
                        .map_err(|e| friendly_yt_error(&e, &track.source))?,
                }
            } else {
                resolve_via_ytdlp_fallback(&state, &track, &settings, false)
                    .await
                    .map_err(|e| friendly_yt_error(&e, &track.source))?
            }
        }
        AudioSource::Youtube => {
            let vid = extract_yt_video_id(&track.page_url)
                .or_else(|| extract_yt_video_id(&track.id));
            let native_res = if let Some(ref v) = vid {
                yt_innertube::resolve_youtube_audio_innertube(&state, v).await
            } else {
                Err("missing video id".to_string())
            };
            match native_res {
                Ok((u, ua)) => (u, Some(ua)),
                Err(_native_err) => {
                    // Fallback to yt-dlp WITHOUT locked browser cookie first
                    match resolve_via_ytdlp_fallback(&state, &track, &settings, false).await {
                        Ok(res) => res,
                        Err(e1) => {
                            if !settings.youtube_browser_cookies.trim().is_empty() {
                                match resolve_via_ytdlp_fallback(&state, &track, &settings, true)
                                    .await
                                {
                                    Ok(res) => res,
                                    Err(e2) => {
                                        let combined = if e2.to_lowercase().contains("could not copy")
                                        {
                                            e1
                                        } else {
                                            e2
                                        };
                                        return Err(friendly_yt_error(&combined, &track.source));
                                    }
                                }
                            } else {
                                return Err(friendly_yt_error(&e1, &track.source));
                            }
                        }
                    }
                }
            }
        }
    };

    {
        let mut cache = state.audio_cache.write().await;
        let now = Instant::now();
        cache.retain(|_, v| v.expires_at > now);
        cache.insert(
            cache_key.clone(),
            CachedAudio {
                direct_url: direct_url.clone(),
                source: track.source.clone(),
                user_agent,
                expires_at: now + ttl,
            },
        );
    }

    let playable_url = state.build_proxy_stream_url_by_key(&cache_key);
    Ok(ResolvedStream {
        playable_url,
        direct_url,
        from_cache: false,
        is_local: false,
        expires_in_secs: ttl_secs,
        track,
    })
}

pub async fn clear_audio_cache(state: &AppState) {
    state.audio_cache.write().await.clear();
}

pub async fn get_cache_count(state: &AppState) -> usize {
    let mut cache = state.audio_cache.write().await;
    let now = Instant::now();
    cache.retain(|_, v| v.expires_at > now);
    cache.len()
}
