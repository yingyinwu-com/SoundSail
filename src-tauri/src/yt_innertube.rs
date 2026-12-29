use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rand::Rng;
use serde_json::{json, Value};

use crate::models::{
    AppState, AudioSource, Track, YtCaptionTrack, YtDeviceCode, YtDevicePollResult, YtOauthTokens,
};
use crate::proxy::DEFAULT_USER_AGENT;

// Public YouTube TV OAuth client used by Stream-Tube / SmartTube
const YT_CLIENT_ID: &str =
    "861556708454-d6dlm3lh05idd8npek18k6be8ba3oc68.apps.googleusercontent.com";
const YT_CLIENT_SECRET: &str = "SboVhoG9s0rNafixCSGGKXAT";
const YT_SCOPE: &str =
    "http://gdata.youtube.com https://www.googleapis.com/auth/youtube-paid-content";
const TV_UA: &str = "Mozilla/5.0 (ChromiumStylePlatform) Cobalt/25.lts.30.1034943-gold (unlike Gecko), Unknown_TV_Unknown_0/Unknown (Unknown, Unknown)";

const WEB_VERSION: &str = "2.20251120.01.00";
const VR_VERSION: &str = "1.65.10";
const VR_UA: &str = "com.google.android.apps.youtube.vr.oculus/1.65.10 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip";
const IOS_VERSION: &str = "20.10.4";
const IOS_UA: &str = "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)";
const VISION_VERSION: &str = "1.02";
const VISION_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15";
const TV5_VERSION: &str = "7.20250923.13.00";
const TV5_UA: &str = "Mozilla/5.0 (SMART-TV; LINUX; Tizen 2.4.0) AppleWebKit/538.1 (KHTML, like Gecko) Version/2.4.0 TV Safari/538.1";

fn oauth_file(state: &AppState) -> PathBuf {
    state.data_dir.join("youtube_oauth.json")
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub fn has_oauth_tokens(state: &AppState) -> bool {
    let p = oauth_file(state);
    fs::read_to_string(p)
        .ok()
        .and_then(|s| serde_json::from_str::<YtOauthTokens>(&s).ok())
        .map(|t| !t.refresh_token.is_empty())
        .unwrap_or(false)
}

pub fn clear_oauth_tokens(state: &AppState) {
    let p = oauth_file(state);
    if p.exists() {
        let _ = fs::remove_file(p);
    }
}

fn load_oauth_tokens(state: &AppState) -> Option<YtOauthTokens> {
    let raw = fs::read_to_string(oauth_file(state)).ok()?;
    serde_json::from_str(&raw).ok()
}

fn save_oauth_tokens(state: &AppState, tokens: &YtOauthTokens) -> Result<(), String> {
    if let Some(parent) = oauth_file(state).parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let content = serde_json::to_string_pretty(tokens).map_err(|e| e.to_string())?;
    fs::write(oauth_file(state), content).map_err(|e| e.to_string())
}

pub async fn yt_device_start(state: &AppState) -> Result<YtDeviceCode, String> {
    let client = state.get_youtube_client().await?;
    let device_id: String = {
        let mut r = rand::thread_rng();
        (0..32).map(|_| format!("{:x}", r.gen_range(0..16u8))).collect()
    };

    let body = json!({
        "client_id": YT_CLIENT_ID,
        "scope": YT_SCOPE,
        "device_id": device_id,
        "device_model": "ytlr::",
    });

    let resp = client
        .post("https://www.youtube.com/o/oauth2/device/code")
        .header("User-Agent", TV_UA)
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("请求 YouTube 设备授权码失败：{}", e))?;
    let json: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析设备授权响应失败：{}", e))?;

    let device_code = json
        .get("device_code")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "未返回 device_code".to_string())?
        .to_string();
    let user_code = json
        .get("user_code")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "未返回 user_code".to_string())?
        .to_string();
    let interval = json.get("interval").and_then(|v| v.as_u64()).unwrap_or(5);
    let verification_url = format!(
        "https://www.youtube.com/activate?user_code={}",
        url::form_urlencoded::byte_serialize(user_code.as_bytes()).collect::<String>()
    );

    Ok(YtDeviceCode {
        device_code,
        user_code,
        verification_url,
        interval,
    })
}

pub async fn yt_device_poll(
    state: &AppState,
    device_code: &str,
) -> Result<YtDevicePollResult, String> {
    let client = state.get_youtube_client().await?;
    let body = json!({
        "client_id": YT_CLIENT_ID,
        "client_secret": YT_CLIENT_SECRET,
        "code": device_code,
        "grant_type": "http://oauth.net/grant_type/device/1.0",
    });

    let resp = client
        .post("https://www.youtube.com/o/oauth2/token")
        .header("User-Agent", TV_UA)
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("轮询 YouTube 授权失败：{}", e))?;
    let json: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析授权结果失败：{}", e))?;

    if let Some(err) = json.get("error").and_then(|v| v.as_str()) {
        return match err {
            "authorization_pending" => Ok(YtDevicePollResult {
                status: "pending".to_string(),
                message: "等待在浏览器中完成授权确认...".to_string(),
            }),
            "slow_down" => Ok(YtDevicePollResult {
                status: "slow_down".to_string(),
                message: "正在等待确认...".to_string(),
            }),
            _ => Ok(YtDevicePollResult {
                status: "error".to_string(),
                message: format!("授权已取消或过期：{}", err),
            }),
        };
    }

    let access_token = json
        .get("access_token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "未收到 access_token".to_string())?
        .to_string();
    let refresh_token = json
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "未收到 refresh_token".to_string())?
        .to_string();
    let expires_in = json.get("expires_in").and_then(|v| v.as_u64()).unwrap_or(3600);

    save_oauth_tokens(
        state,
        &YtOauthTokens {
            access_token,
            refresh_token,
            expires_at: now_unix() + expires_in.saturating_sub(60),
        },
    )?;

    state.audio_cache.write().await.clear();

    Ok(YtDevicePollResult {
        status: "approved".to_string(),
        message: "YouTube 账号授权成功".to_string(),
    })
}

async fn get_valid_access_token(state: &AppState) -> Option<String> {
    let tokens = load_oauth_tokens(state)?;
    if tokens.expires_at > now_unix() && !tokens.access_token.is_empty() {
        return Some(tokens.access_token);
    }

    let client = state.get_youtube_client().await.ok()?;
    let body = json!({
        "client_id": YT_CLIENT_ID,
        "client_secret": YT_CLIENT_SECRET,
        "refresh_token": tokens.refresh_token,
        "grant_type": "refresh_token",
    });
    let resp = client
        .post("https://www.youtube.com/o/oauth2/token")
        .header("User-Agent", TV_UA)
        .json(&body)
        .send()
        .await
        .ok()?;
    let json: Value = resp.json().await.ok()?;
    let access_token = json.get("access_token")?.as_str()?.to_string();
    let expires_in = json.get("expires_in").and_then(|v| v.as_u64()).unwrap_or(3600);

    let updated = YtOauthTokens {
        access_token: access_token.clone(),
        refresh_token: tokens.refresh_token,
        expires_at: now_unix() + expires_in.saturating_sub(60),
    };
    let _ = save_oauth_tokens(state, &updated);
    Some(access_token)
}

async fn get_visitor_data(state: &AppState) -> String {
    {
        let guard = state.yt_visitor_data.read().await;
        if let Some((vd, at)) = guard.as_ref() {
            if at.elapsed() < Duration::from_secs(6 * 3600) {
                return vd.clone();
            }
        }
    }

    let Ok(client) = state.get_youtube_client().await else {
        return String::new();
    };
    let body = json!({
        "context": {
            "client": {
                "clientName": "WEB",
                "clientVersion": WEB_VERSION,
                "hl": "en",
                "gl": "US"
            }
        }
    });
    let Ok(resp) = client
        .post("https://www.youtube.com/youtubei/v1/visitor_id?prettyPrint=false")
        .json(&body)
        .send()
        .await
    else {
        return String::new();
    };
    let Ok(json) = resp.json::<Value>().await else {
        return String::new();
    };
    let vd = json
        .get("responseContext")
        .and_then(|r| r.get("visitorData"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if !vd.is_empty() {
        *state.yt_visitor_data.write().await = Some((vd.clone(), Instant::now()));
    }
    vd
}

fn cache_captions_from_player(video_id: &str, json: &Value, state: &AppState) {
    let Some(arr) = json
        .get("captions")
        .and_then(|c| c.get("playerCaptionsTracklistRenderer"))
        .and_then(|r| r.get("captionTracks"))
        .and_then(|a| a.as_array())
    else {
        return;
    };
    let tracks: Vec<YtCaptionTrack> = arr
        .iter()
        .filter_map(|item| {
            let base_url = item.get("baseUrl")?.as_str()?.to_string();
            let language_code = item
                .get("languageCode")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let name = item
                .get("name")
                .and_then(|n| n.get("simpleText"))
                .and_then(|v| v.as_str())
                .unwrap_or(&language_code)
                .to_string();
            Some(YtCaptionTrack {
                language_code,
                name,
                base_url,
            })
        })
        .collect();
    if !tracks.is_empty() {
        if let Ok(mut guard) = state.yt_captions_cache.try_write() {
            guard.insert(video_id.to_string(), tracks);
        }
    }
}

fn pick_best_audio_url(json: &Value) -> Option<String> {
    let arr = json
        .get("streamingData")
        .and_then(|s| s.get("adaptiveFormats"))
        .and_then(|f| f.as_array())?;

    let mut candidates: Vec<(u64, String)> = Vec::new();
    for fmt in arr {
        let mime = fmt.get("mimeType").and_then(|v| v.as_str()).unwrap_or("");
        if !mime.starts_with("audio/") {
            continue;
        }
        let Some(url) = fmt
            .get("url")
            .and_then(|v| v.as_str())
            .filter(|u| u.starts_with("http"))
        else {
            continue;
        };
        let bitrate = fmt.get("bitrate").and_then(|v| v.as_u64()).unwrap_or(0);
        // Slightly prefer audio/mp4 (AAC) for widest WebView2 compatibility
        let boost = if mime.starts_with("audio/mp4") {
            50_000
        } else {
            0
        };
        candidates.push((bitrate + boost, url.to_string()));
    }

    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    candidates.into_iter().next().map(|(_, u)| u)
}

pub async fn resolve_youtube_audio_innertube(
    state: &AppState,
    video_id: &str,
) -> Result<(String, String), String> {
    let client = state.get_youtube_client().await?;
    let mut last_reason = String::new();

    // 1. If user signed in via YouTube TV OAuth device code, prioritize TVHTML5 with Bearer token
    if let Some(token) = get_valid_access_token(state).await {
        let tv_body = json!({
            "videoId": video_id,
            "contentCheckOk": true,
            "racyCheckOk": true,
            "context": {
                "client": {
                    "clientName": "TVHTML5",
                    "clientVersion": TV5_VERSION,
                    "deviceMake": "Samsung",
                    "deviceModel": "UKS9800",
                    "osName": "Tizen",
                    "osVersion": "2.4.0",
                    "hl": "zh-CN",
                    "gl": "US"
                }
            }
        });
        if let Ok(resp) = client
            .post("https://www.youtube.com/youtubei/v1/player?prettyPrint=false")
            .header("User-Agent", TV5_UA)
            .header("X-YouTube-Client-Name", "7")
            .header("X-YouTube-Client-Version", TV5_VERSION)
            .header("Origin", "https://www.youtube.com")
            .header("Authorization", format!("Bearer {}", token))
            .json(&tv_body)
            .send()
            .await
        {
            if let Ok(j) = resp.json::<Value>().await {
                cache_captions_from_player(video_id, &j, state);
                if let Some(u) = pick_best_audio_url(&j) {
                    return Ok((u, TV5_UA.to_string()));
                }
                if let Some(r) = j
                    .get("playabilityStatus")
                    .and_then(|p| p.get("reason"))
                    .and_then(|v| v.as_str())
                {
                    last_reason = r.to_string();
                }
            }
        }
    }

    let vd = get_visitor_data(state).await;

    // 2. Anonymous ANDROID_VR (direct audio-only adaptiveFormats, zero yt-dlp)
    let vr_body = json!({
        "videoId": video_id,
        "contentCheckOk": true,
        "racyCheckOk": true,
        "context": {
            "client": {
                "clientName": "ANDROID_VR",
                "clientVersion": VR_VERSION,
                "deviceMake": "Oculus",
                "deviceModel": "Quest 3",
                "androidSdkVersion": 32,
                "osName": "Android",
                "osVersion": "12L",
                "hl": "zh-CN",
                "gl": "US",
                "visitorData": vd
            }
        }
    });
    if let Ok(resp) = client
        .post("https://www.youtube.com/youtubei/v1/player?prettyPrint=false")
        .header("User-Agent", VR_UA)
        .header("X-YouTube-Client-Name", "28")
        .header("X-YouTube-Client-Version", VR_VERSION)
        .header("X-Goog-Visitor-Id", &vd)
        .json(&vr_body)
        .send()
        .await
    {
        if let Ok(j) = resp.json::<Value>().await {
            cache_captions_from_player(video_id, &j, state);
            if let Some(u) = pick_best_audio_url(&j) {
                return Ok((u, VR_UA.to_string()));
            }
            if let Some(r) = j
                .get("playabilityStatus")
                .and_then(|p| p.get("reason"))
                .and_then(|v| v.as_str())
            {
                last_reason = r.to_string();
            }
        }
    }

    // 3. Anonymous iOS client fallback
    let ios_body = json!({
        "videoId": video_id,
        "contentCheckOk": true,
        "racyCheckOk": true,
        "context": {
            "client": {
                "clientName": "IOS",
                "clientVersion": IOS_VERSION,
                "deviceMake": "Apple",
                "deviceModel": "iPhone16,2",
                "osName": "iPhone",
                "osVersion": "18.3.2.22D82",
                "hl": "zh-CN",
                "gl": "US"
            }
        }
    });
    if let Ok(resp) = client
        .post("https://www.youtube.com/youtubei/v1/player?prettyPrint=false")
        .header("User-Agent", IOS_UA)
        .header("X-YouTube-Client-Name", "5")
        .header("X-YouTube-Client-Version", IOS_VERSION)
        .json(&ios_body)
        .send()
        .await
    {
        if let Ok(j) = resp.json::<Value>().await {
            cache_captions_from_player(video_id, &j, state);
            if let Some(u) = pick_best_audio_url(&j) {
                return Ok((u, IOS_UA.to_string()));
            }
        }
    }

    // 4. Anonymous visionOS client fallback
    let vis_body = json!({
        "videoId": video_id,
        "contentCheckOk": true,
        "racyCheckOk": true,
        "context": {
            "client": {
                "clientName": "VISIONOS",
                "clientVersion": VISION_VERSION,
                "deviceMake": "Apple",
                "deviceModel": "RealityDevice17,1",
                "osName": "visionOS",
                "osVersion": "26.5.23O471",
                "hl": "zh-CN",
                "gl": "US",
                "visitorData": vd
            }
        }
    });
    if let Ok(resp) = client
        .post("https://www.youtube.com/youtubei/v1/player?prettyPrint=false")
        .header("User-Agent", VISION_UA)
        .header("X-YouTube-Client-Name", "101")
        .header("X-YouTube-Client-Version", VISION_VERSION)
        .header("X-Goog-Visitor-Id", &vd)
        .json(&vis_body)
        .send()
        .await
    {
        if let Ok(j) = resp.json::<Value>().await {
            cache_captions_from_player(video_id, &j, state);
            if let Some(u) = pick_best_audio_url(&j) {
                return Ok((u, VISION_UA.to_string()));
            }
        }
    }

    // 5. Third-party fallback API pool (custom Cobalt / Piped / Invidious or built-in mirrors)
    if let Some(res) = resolve_via_third_party_api(state, video_id).await {
        return Ok(res);
    }

    Err(if last_reason.is_empty() {
        "Innertube 未返回可用纯音频流".to_string()
    } else {
        last_reason
    })
}

async fn resolve_via_third_party_api(state: &AppState, video_id: &str) -> Option<(String, String)> {
    let custom_api = state
        .settings
        .read()
        .await
        .youtube_fallback_api
        .trim()
        .trim_end_matches('/')
        .to_string();

    let candidates: Vec<String> = if !custom_api.is_empty() {
        vec![custom_api]
    } else {
        vec![
            "https://pipedapi.kavin.rocks".to_string(),
            "https://api.piped.yt".to_string(),
            "https://invidious.nerdvpn.de".to_string(),
            "https://inv.nadeko.net".to_string(),
        ]
    };

    let client = state.get_youtube_client().await.ok()?;
    let req_timeout = Duration::from_secs(4);
    let watch_url = format!("https://www.youtube.com/watch?v={}", video_id);

    for base in candidates {
        let lower = base.to_lowercase();
        let is_cobalt_hint = lower.contains("cobalt");
        let is_inv_hint = lower.contains("invidious") || lower.contains("inv.");
        let is_piped_hint = lower.contains("piped");

        // Cobalt protocol check first if hinted
        if is_cobalt_hint {
            if let Some(u) = try_cobalt_api(&client, &base, &watch_url, req_timeout).await {
                return Some((u, DEFAULT_USER_AGENT.to_string()));
            }
        }

        // Piped protocol
        if !is_inv_hint {
            if let Some(u) = try_piped_api(&client, &base, video_id, req_timeout).await {
                return Some((u, DEFAULT_USER_AGENT.to_string()));
            }
        }

        // Invidious protocol
        if !is_piped_hint {
            if let Some(u) = try_invidious_api(&client, &base, video_id, req_timeout).await {
                return Some((u, DEFAULT_USER_AGENT.to_string()));
            }
        }

        // Fallback Cobalt probe for custom unhinted endpoints
        if !is_cobalt_hint && !is_piped_hint && !is_inv_hint {
            if let Some(u) = try_cobalt_api(&client, &base, &watch_url, req_timeout).await {
                return Some((u, DEFAULT_USER_AGENT.to_string()));
            }
        }
    }

    None
}

async fn try_cobalt_api(
    client: &reqwest::Client,
    base: &str,
    watch_url: &str,
    timeout: Duration,
) -> Option<String> {
    let body = json!({
        "url": watch_url,
        "downloadMode": "audio",
        "audioFormat": "best"
    });
    let resp = client
        .post(format!("{}/", base))
        .header("Accept", "application/json")
        .header("User-Agent", DEFAULT_USER_AGENT)
        .timeout(timeout)
        .json(&body)
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let j: Value = resp.json().await.ok()?;
    let status = j.get("status").and_then(|v| v.as_str()).unwrap_or("");
    if matches!(status, "tunnel" | "redirect" | "stream") {
        return j
            .get("url")
            .and_then(|v| v.as_str())
            .filter(|u| u.starts_with("http"))
            .map(String::from);
    }
    None
}

async fn try_piped_api(
    client: &reqwest::Client,
    base: &str,
    video_id: &str,
    timeout: Duration,
) -> Option<String> {
    let resp = client
        .get(format!("{}/streams/{}", base, video_id))
        .header("User-Agent", DEFAULT_USER_AGENT)
        .timeout(timeout)
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let j: Value = resp.json().await.ok()?;
    let streams = j.get("audioStreams").and_then(|v| v.as_array())?;
    let mut best: Option<(u64, String)> = None;
    for s in streams {
        let Some(url) = s
            .get("url")
            .and_then(|v| v.as_str())
            .filter(|u| u.starts_with("http"))
        else {
            continue;
        };
        let bitrate = s.get("bitrate").and_then(|v| v.as_u64()).unwrap_or(0);
        let mime = s.get("mimeType").and_then(|v| v.as_str()).unwrap_or("");
        let boost = if mime.contains("mp4") || mime.contains("m4a") {
            50_000
        } else {
            0
        };
        let score = bitrate + boost;
        if best.as_ref().map(|(b, _)| score > *b).unwrap_or(true) {
            best = Some((score, url.to_string()));
        }
    }
    best.map(|(_, u)| u)
}

async fn try_invidious_api(
    client: &reqwest::Client,
    base: &str,
    video_id: &str,
    timeout: Duration,
) -> Option<String> {
    let resp = client
        .get(format!(
            "{}/api/v1/videos/{}?fields=adaptiveFormats",
            base, video_id
        ))
        .header("User-Agent", DEFAULT_USER_AGENT)
        .timeout(timeout)
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let j: Value = resp.json().await.ok()?;
    let formats = j.get("adaptiveFormats").and_then(|v| v.as_array())?;
    let mut best: Option<(u64, String)> = None;
    for fmt in formats {
        let mime = fmt.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if !mime.starts_with("audio/") {
            continue;
        }
        let Some(url) = fmt
            .get("url")
            .and_then(|v| v.as_str())
            .filter(|u| u.starts_with("http"))
        else {
            continue;
        };
        let bitrate = fmt
            .get("bitrate")
            .and_then(|v| {
                v.as_u64()
                    .or_else(|| v.as_str().and_then(|s| s.parse::<u64>().ok()))
            })
            .unwrap_or(0);
        let boost = if mime.starts_with("audio/mp4") {
            50_000
        } else {
            0
        };
        let score = bitrate + boost;
        if best.as_ref().map(|(b, _)| score > *b).unwrap_or(true) {
            best = Some((score, url.to_string()));
        }
    }
    best.map(|(_, u)| u)
}

fn parse_yt_duration(text: &str) -> Option<f64> {
    let parts: Vec<f64> = text
        .trim()
        .split(':')
        .filter_map(|p| p.trim().parse::<f64>().ok())
        .collect();
    match parts.len() {
        2 => Some(parts[0] * 60.0 + parts[1]),
        3 => Some(parts[0] * 3600.0 + parts[1] * 60.0 + parts[2]),
        _ => None,
    }
}

fn collect_video_renderers(val: &Value, out: &mut Vec<Track>, seen: &mut std::collections::HashSet<String>, limit: usize) {
    if out.len() >= limit {
        return;
    }
    match val {
        Value::Object(map) => {
            if let Some(vr) = map.get("videoRenderer").and_then(|v| v.as_object()) {
                let vid = vr
                    .get("videoId")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim();
                if !vid.is_empty() && seen.insert(vid.to_string()) {
                    let duration_text = vr
                        .get("lengthText")
                        .and_then(|l| l.get("simpleText"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    // Skip live streams / entries without finite duration
                    if let Some(duration) = parse_yt_duration(duration_text) {
                        let title = vr
                            .get("title")
                            .and_then(|t| t.get("runs"))
                            .and_then(|r| r.as_array())
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(|x| x.get("text").and_then(|v| v.as_str()))
                                    .collect::<String>()
                            })
                            .or_else(|| {
                                vr.get("title")
                                    .and_then(|t| t.get("simpleText"))
                                    .and_then(|v| v.as_str())
                                    .map(String::from)
                            })
                            .unwrap_or_else(|| vid.to_string());
                        let artist = vr
                            .get("ownerText")
                            .or_else(|| vr.get("longBylineText"))
                            .and_then(|o| o.get("runs"))
                            .and_then(|r| r.as_array())
                            .and_then(|arr| arr.first())
                            .and_then(|x| x.get("text"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("YouTube")
                            .to_string();
                        let cover = vr
                            .get("thumbnail")
                            .and_then(|t| t.get("thumbnails"))
                            .and_then(|a| a.as_array())
                            .and_then(|arr| arr.last())
                            .and_then(|o| o.get("url"))
                            .and_then(|v| v.as_str())
                            .map(|u| {
                                if u.starts_with("//") {
                                    format!("https:{}", u)
                                } else {
                                    u.to_string()
                                }
                            });
                        out.push(Track {
                            id: format!("yt:{}", vid),
                            source: AudioSource::Youtube,
                            title,
                            artist,
                            duration: Some(duration),
                            cover,
                            page_url: format!("https://www.youtube.com/watch?v={}", vid),
                            local_lrc_path: None,
                            local_audio_path: None,
                            badge: None,
                            cid: None,
                            aid: None,
                            part_index: None,
                            page_count: None,
                        });
                        if out.len() >= limit {
                            return;
                        }
                    }
                }
            }
            for v in map.values() {
                collect_video_renderers(v, out, seen, limit);
                if out.len() >= limit {
                    return;
                }
            }
        }
        Value::Array(arr) => {
            for v in arr {
                collect_video_renderers(v, out, seen, limit);
                if out.len() >= limit {
                    return;
                }
            }
        }
        _ => {}
    }
}

/// Fast direct search against YouTube main site (www.youtube.com, NOT YouTube Music).
/// Returns music videos from main YouTube while playback still fetches audio-only stream.
pub async fn search_youtube_web(
    state: &AppState,
    keyword: &str,
    limit: usize,
) -> Result<Vec<Track>, String> {
    search_youtube_web_sorted(state, keyword, limit, None).await
}

pub async fn search_youtube_web_sorted(
    state: &AppState,
    keyword: &str,
    limit: usize,
    sp: Option<&str>,
) -> Result<Vec<Track>, String> {
    let client = state.get_youtube_client().await?;
    let mut body = json!({
        "query": keyword,
        "context": {
            "client": {
                "clientName": "WEB",
                "clientVersion": WEB_VERSION,
                "hl": "zh-CN",
                "gl": "US"
            }
        }
    });
    if let Some(params) = sp.filter(|s| !s.is_empty()) {
        if let Some(obj) = body.as_object_mut() {
            obj.insert("params".to_string(), Value::String(params.to_string()));
        }
    }
    let resp = client
        .post("https://www.youtube.com/youtubei/v1/search?prettyPrint=false")
        .header("User-Agent", DEFAULT_USER_AGENT)
        .header("Origin", "https://www.youtube.com")
        .header("Referer", "https://www.youtube.com/")
        .timeout(Duration::from_secs(10))
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("请求 YouTube 主站搜索失败：{}", e))?;
    let json: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析 YouTube 主站搜索响应失败：{}", e))?;

    let mut tracks = Vec::new();
    let mut seen = std::collections::HashSet::new();
    collect_video_renderers(&json, &mut tracks, &mut seen, limit);
    Ok(tracks)
}

pub async fn fetch_youtube_captions(
    state: &AppState,
    video_id: &str,
) -> Result<Option<(String, String)>, String> {
    let tracks = state
        .yt_captions_cache
        .read()
        .await
        .get(video_id)
        .cloned()
        .unwrap_or_default();
    if tracks.is_empty() {
        return Ok(None);
    }

    let chosen = tracks
        .iter()
        .find(|t| t.language_code.to_lowercase().starts_with("zh"))
        .or_else(|| tracks.iter().find(|t| t.language_code.to_lowercase().starts_with("en")))
        .unwrap_or(&tracks[0]);

    let url = if chosen.base_url.contains("fmt=") {
        chosen.base_url.clone()
    } else {
        format!("{}&fmt=json3", chosen.base_url)
    };

    let client = state.get_youtube_client().await?;
    let json: Value = client
        .get(&url)
        .header("User-Agent", VR_UA)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    let Some(events) = json.get("events").and_then(|v| v.as_array()) else {
        return Ok(None);
    };

    let mut lines = Vec::new();
    for ev in events {
        let start_ms = ev.get("tStartMs").and_then(|v| v.as_u64()).unwrap_or(0);
        let Some(segs) = ev.get("segs").and_then(|s| s.as_array()) else {
            continue;
        };
        let text: String = segs
            .iter()
            .filter_map(|s| s.get("utf8").and_then(|v| v.as_str()))
            .collect::<String>()
            .replace('\n', " ")
            .trim()
            .to_string();
        if text.is_empty() {
            continue;
        }
        let m = start_ms / 60_000;
        let s = (start_ms % 60_000) / 1000;
        let cs = (start_ms % 1000) / 10;
        lines.push(format!("[{:02}:{:02}.{:02}]{}", m, s, cs, text));
    }
    if lines.len() < 4 {
        return Ok(None);
    }

    Ok(Some((chosen.name.clone(), lines.join("\n"))))
}
