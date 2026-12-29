use std::io::SeekFrom;
use std::path::Path;
use std::sync::Arc;

use axum::{
    body::Body,
    extract::{Query, State},
    http::{header, HeaderMap, HeaderValue, Method, StatusCode},
    response::{IntoResponse, Response},
    routing::any,
    Router,
};
use futures_util::stream;
use serde::Deserialize;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio::net::TcpListener;

use crate::models::{AppState, AudioSource};

pub const DEFAULT_USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

// Browser-blocked ports (Fetch spec / Chromium / WebView2); mirrors Jmiao11/bili-music proxy.rs
const BROWSER_BLOCKED_PORTS: &[u16] = &[
    0, 1, 7, 9, 11, 13, 15, 17, 19, 20, 21, 22, 23, 25, 37, 42, 43, 53, 69, 77, 79, 87, 95, 101,
    102, 103, 104, 109, 110, 111, 113, 115, 117, 119, 123, 135, 137, 139, 143, 161, 179, 389, 427,
    465, 512, 513, 514, 515, 526, 530, 531, 532, 540, 548, 554, 556, 563, 587, 601, 636, 989, 990,
    993, 995, 1719, 1720, 1723, 2049, 3659, 4045, 4190, 5060, 5061, 6000, 6566, 6665, 6666, 6667,
    6668, 6669, 6679, 6697, 10080,
];

#[derive(Deserialize)]
struct StreamQuery {
    key: Option<String>,
    url: Option<String>,
    source: Option<String>,
    token: String,
}

#[derive(Deserialize)]
struct LocalQuery {
    path: String,
    token: String,
}

async fn bind_browser_safe_loopback() -> Result<(TcpListener, u16), String> {
    let mut rejected = Vec::new();
    for _ in 0..32 {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| format!("启动本地代理监听失败：{}", e))?;
        let port = listener
            .local_addr()
            .map_err(|e| format!("获取本地代理端口失败：{}", e))?
            .port();
        if !BROWSER_BLOCKED_PORTS.contains(&port) {
            return Ok((listener, port));
        }
        rejected.push(listener);
    }
    Err("无法分配浏览器可用的本地音频代理端口".to_string())
}

pub async fn start_proxy_server(state: Arc<AppState>) -> Result<u16, String> {
    let (listener, port) = bind_browser_safe_loopback().await?;

    let app = Router::new()
        .route("/stream", any(handle_stream))
        .route("/local", any(handle_local))
        .with_state(state);

    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    Ok(port)
}

fn infer_mime_from_url(target_url: &str) -> Option<&'static str> {
    let lower = target_url.to_lowercase();
    if lower.contains("mime=audio%2fmp4")
        || lower.contains("mime=audio/mp4")
        || lower.contains(".m4a")
        || lower.contains(".m4s")
    {
        Some("audio/mp4")
    } else if lower.contains("mime=audio%2fwebm")
        || lower.contains("mime=audio/webm")
        || lower.contains(".webm")
    {
        Some("audio/webm")
    } else if lower.contains(".mp3") {
        Some("audio/mpeg")
    } else if lower.contains(".flac") {
        Some("audio/flac")
    } else if lower.contains(".ogg") || lower.contains(".opus") {
        Some("audio/ogg")
    } else {
        None
    }
}

fn mime_for_extension(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "m4a" | "mp4" | "aac" | "m4s" => Some("audio/mp4"),
        "mp3" => Some("audio/mpeg"),
        "webm" => Some("audio/webm"),
        "ogg" | "opus" => Some("audio/ogg"),
        "flac" => Some("audio/flac"),
        "wav" => Some("audio/wav"),
        _ => None,
    }
}

async fn handle_stream(
    State(state): State<Arc<AppState>>,
    method: Method,
    headers: HeaderMap,
    Query(query): Query<StreamQuery>,
) -> Response {
    if method == Method::OPTIONS {
        return build_cors_preflight();
    }
    if method != Method::GET && method != Method::HEAD {
        return text_error(StatusCode::METHOD_NOT_ALLOWED, "method not allowed");
    }
    if query.token != state.proxy_token {
        return text_error(StatusCode::FORBIDDEN, "forbidden");
    }

    let (target_url, is_bilibili, custom_ua) = if let Some(key) = query.key.as_deref() {
        let guard = state.audio_cache.read().await;
        let Some(entry) = guard.get(key) else {
            return text_error(StatusCode::NOT_FOUND, "stream cache expired");
        };
        (
            entry.direct_url.clone(),
            entry.source == AudioSource::Bilibili,
            entry.user_agent.clone(),
        )
    } else if let (Some(url), Some(src)) = (query.url, query.source) {
        (url, src == "bilibili", None)
    } else {
        return text_error(StatusCode::BAD_REQUEST, "missing stream target");
    };

    let target_url = target_url.trim().to_string();
    if !(target_url.starts_with("http://") || target_url.starts_with("https://")) {
        return text_error(StatusCode::BAD_REQUEST, "invalid url");
    }

    let client = if is_bilibili {
        state.bili_client.clone()
    } else {
        match state.get_youtube_client().await {
            Ok(c) => c,
            Err(err) => return text_error(StatusCode::BAD_GATEWAY, &err),
        }
    };

    let req_builder = if method == Method::HEAD {
        client.head(&target_url)
    } else {
        client.get(&target_url)
    };

    let ua = custom_ua
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(DEFAULT_USER_AGENT);
    let mut req_builder = req_builder
        .header("User-Agent", ua)
        .header("Accept-Encoding", "identity");

    if is_bilibili {
        req_builder = req_builder
            .header("Referer", "https://www.bilibili.com/")
            .header("Origin", "https://www.bilibili.com");
        let cookie = state.settings.read().await.bilibili_cookie.trim().to_string();
        if !cookie.is_empty() {
            req_builder = req_builder.header("Cookie", cookie);
        }
    }

    if let Some(range_val) = headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
        req_builder = req_builder.header("Range", range_val);
    }
    if let Some(if_range) = headers.get(header::IF_RANGE).and_then(|v| v.to_str().ok()) {
        req_builder = req_builder.header("If-Range", if_range);
    }

    let upstream = match req_builder.send().await {
        Ok(resp) => resp,
        Err(err) => {
            return text_error(StatusCode::BAD_GATEWAY, &format!("upstream error: {}", err));
        }
    };

    let status = StatusCode::from_u16(upstream.status().as_u16())
        .unwrap_or(StatusCode::BAD_GATEWAY);

    let mut resp_headers = HeaderMap::new();
    for key in [
        "content-length",
        "content-range",
        "accept-ranges",
        "etag",
        "last-modified",
        "cache-control",
    ] {
        if let Some(raw_val) = upstream.headers().get(key).and_then(|v| v.to_str().ok()) {
            if let Ok(hv) = HeaderValue::from_str(raw_val) {
                resp_headers.insert(header::HeaderName::from_static(key), hv);
            }
        }
    }

    // Critical fix for WebView2 <audio> NotSupportedError:
    // Bilibili DASH .m4s and some YouTube CDNs return `video/mp4` / `video/webm` / `application/octet-stream`,
    // which causes HTMLAudioElement to reject the stream. Normalize to audio/* MIME types.
    let raw_ct = upstream
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .unwrap_or("");
    let lower_ct = raw_ct.to_ascii_lowercase();
    let normalized_ct = if status.is_success() {
        if is_bilibili
            && (raw_ct.is_empty()
                || lower_ct == "application/octet-stream"
                || lower_ct.starts_with("video/mp4"))
        {
            "audio/mp4"
        } else if lower_ct.starts_with("video/mp4") {
            "audio/mp4"
        } else if lower_ct.starts_with("video/webm") {
            "audio/webm"
        } else if raw_ct.is_empty() || lower_ct == "application/octet-stream" {
            infer_mime_from_url(&target_url).unwrap_or("audio/mp4")
        } else {
            raw_ct
        }
    } else {
        raw_ct
    };
    if let Ok(hv) = HeaderValue::from_str(normalized_ct) {
        resp_headers.insert(header::CONTENT_TYPE, hv);
    }

    resp_headers.insert(
        header::ACCESS_CONTROL_ALLOW_ORIGIN,
        HeaderValue::from_static("*"),
    );
    resp_headers.insert(
        header::ACCESS_CONTROL_EXPOSE_HEADERS,
        HeaderValue::from_static(
            "Accept-Ranges, Content-Length, Content-Range, Content-Type, ETag, Last-Modified",
        ),
    );
    if !resp_headers.contains_key(header::ACCEPT_RANGES) {
        resp_headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    }

    let body = if method == Method::HEAD {
        Body::empty()
    } else {
        Body::from_stream(upstream.bytes_stream())
    };

    (status, resp_headers, body).into_response()
}

fn parse_range_header(range_val: &str, total_len: u64) -> Option<(u64, u64)> {
    let spec = range_val.trim().strip_prefix("bytes=")?;
    let (start_s, end_s) = spec.split_once('-')?;
    if start_s.is_empty() {
        let suffix: u64 = end_s.parse().ok()?;
        let start = total_len.saturating_sub(suffix);
        Some((start, total_len.saturating_sub(1)))
    } else {
        let start: u64 = start_s.parse().ok()?;
        if start >= total_len {
            return None;
        }
        let end = if end_s.is_empty() {
            total_len - 1
        } else {
            end_s.parse::<u64>().ok()?.min(total_len - 1)
        };
        if end < start {
            return None;
        }
        Some((start, end))
    }
}

async fn handle_local(
    State(state): State<Arc<AppState>>,
    method: Method,
    headers: HeaderMap,
    Query(query): Query<LocalQuery>,
) -> Response {
    if method == Method::OPTIONS {
        return build_cors_preflight();
    }
    if method != Method::GET && method != Method::HEAD {
        return text_error(StatusCode::METHOD_NOT_ALLOWED, "method not allowed");
    }
    if query.token != state.proxy_token {
        return text_error(StatusCode::FORBIDDEN, "forbidden");
    }

    let path = Path::new(&query.path);
    let Some(mime) = mime_for_extension(path) else {
        return text_error(StatusCode::BAD_REQUEST, "unsupported audio extension");
    };

    let mut file = match tokio::fs::File::open(path).await {
        Ok(f) => f,
        Err(_) => return text_error(StatusCode::NOT_FOUND, "file not found"),
    };
    let meta = match file.metadata().await {
        Ok(m) if m.is_file() => m,
        _ => return text_error(StatusCode::NOT_FOUND, "file not found"),
    };
    let total_len = meta.len();

    let (status, start, end) =
        if let Some(range_val) = headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
            match parse_range_header(range_val, total_len) {
                Some((s, e)) => (StatusCode::PARTIAL_CONTENT, s, e),
                None => {
                    let mut h = HeaderMap::new();
                    if let Ok(hv) = HeaderValue::from_str(&format!("bytes */{}", total_len)) {
                        h.insert(header::CONTENT_RANGE, hv);
                    }
                    return (StatusCode::RANGE_NOT_SATISFIABLE, h, Body::empty()).into_response();
                }
            }
        } else {
            (StatusCode::OK, 0, total_len.saturating_sub(1))
        };

    let chunk_len = if total_len == 0 {
        0
    } else {
        end - start + 1
    };

    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    resp_headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    resp_headers.insert(
        header::ACCESS_CONTROL_ALLOW_ORIGIN,
        HeaderValue::from_static("*"),
    );
    if let Ok(hv) = HeaderValue::from_str(&chunk_len.to_string()) {
        resp_headers.insert(header::CONTENT_LENGTH, hv);
    }
    if status == StatusCode::PARTIAL_CONTENT {
        if let Ok(hv) = HeaderValue::from_str(&format!("bytes {}-{}/{}", start, end, total_len)) {
            resp_headers.insert(header::CONTENT_RANGE, hv);
        }
    }

    if method == Method::HEAD || chunk_len == 0 {
        return (status, resp_headers, Body::empty()).into_response();
    }

    if start > 0 && file.seek(SeekFrom::Start(start)).await.is_err() {
        return text_error(StatusCode::INTERNAL_SERVER_ERROR, "seek failed");
    }

    let body_stream = stream::unfold((file, chunk_len), |(mut f, mut remaining)| async move {
        if remaining == 0 {
            return None;
        }
        let to_read = remaining.min(64 * 1024) as usize;
        let mut buf = vec![0u8; to_read];
        match f.read(&mut buf).await {
            Ok(0) => None,
            Ok(n) => {
                buf.truncate(n);
                remaining -= n as u64;
                Some((Ok::<_, std::io::Error>(buf), (f, remaining)))
            }
            Err(e) => Some((Err(e), (f, 0))),
        }
    });

    (status, resp_headers, Body::from_stream(body_stream)).into_response()
}

fn build_cors_preflight() -> Response {
    let mut headers = HeaderMap::new();
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_ORIGIN,
        HeaderValue::from_static("*"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, HEAD, OPTIONS"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static("Range, Content-Type"),
    );
    (StatusCode::NO_CONTENT, headers, Body::empty()).into_response()
}

fn text_error(status: StatusCode, msg: &str) -> Response {
    (status, msg.to_string()).into_response()
}
