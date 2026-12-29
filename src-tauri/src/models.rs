use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use tauri::menu::{CheckMenuItem, MenuItem};
use tauri::Wry;
use tokio::sync::RwLock;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AudioSource {
    Bilibili,
    Youtube,
}

fn default_yt_dlp_path() -> String {
    String::new()
}

fn default_volume() -> f32 {
    0.85
}

fn default_play_mode() -> String {
    "order".to_string()
}

fn default_lyric_font_size() -> u16 {
    25
}

fn default_lyric_color() -> String {
    "#f8fafc".to_string()
}

fn default_theme() -> String {
    "system".to_string()
}

fn default_cache_ttl_hours() -> u64 {
    6
}

fn default_true() -> bool {
    true
}

fn default_shortcut_play_pause() -> String {
    "Ctrl+Alt+P".to_string()
}

fn default_shortcut_prev() -> String {
    "Ctrl+Alt+Left".to_string()
}

fn default_shortcut_next() -> String {
    "Ctrl+Alt+Right".to_string()
}

fn default_shortcut_lyric() -> String {
    "Ctrl+Alt+L".to_string()
}

fn default_startup_play_mode() -> String {
    "resume".to_string()
}

fn default_first_run_track_url() -> String {
    "BV1ku2KzWEas".to_string()
}

pub fn default_recommend_keywords() -> Vec<String> {
    vec![
        "音乐", "歌", "翻唱", "MV", "Live", "现场", "演奏", "钢琴",
        "纯音乐", "OST", "电台", "助眠", "Lo-Fi", "弹唱", "单曲", "BGM",
    ]
    .into_iter()
    .map(String::from)
    .collect()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    #[serde(default = "default_yt_dlp_path")]
    pub yt_dlp_path: String,
    #[serde(default)]
    pub youtube_proxy: String,
    #[serde(default)]
    pub bilibili_cookie: String,
    #[serde(default = "default_volume")]
    pub volume: f32,
    #[serde(default = "default_play_mode")]
    pub play_mode: String,
    #[serde(default = "default_lyric_font_size")]
    pub lyric_font_size: u16,
    #[serde(default = "default_lyric_color")]
    pub lyric_color: String,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default)]
    pub youtube_browser_cookies: String,
    #[serde(default = "default_recommend_keywords")]
    pub recommend_keywords: Vec<String>,
    #[serde(default)]
    pub download_dir: String,
    #[serde(default = "default_cache_ttl_hours")]
    pub cache_ttl_hours: u64,
    #[serde(default)]
    pub search_history: Vec<String>,
    #[serde(default = "default_true")]
    pub global_shortcuts_enabled: bool,
    #[serde(default = "default_shortcut_play_pause")]
    pub shortcut_play_pause: String,
    #[serde(default = "default_shortcut_prev")]
    pub shortcut_prev: String,
    #[serde(default = "default_shortcut_next")]
    pub shortcut_next: String,
    #[serde(default = "default_shortcut_lyric")]
    pub shortcut_lyric: String,
    #[serde(default)]
    pub youtube_fallback_api: String,
    #[serde(default = "default_true")]
    pub youtube_auto_bili_fallback: bool,
    #[serde(default = "default_startup_play_mode")]
    pub startup_play_mode: String,
    #[serde(default = "default_first_run_track_url")]
    pub first_run_track_url: String,
    #[serde(default)]
    pub first_run_played: bool,
    #[serde(default)]
    pub last_track: Option<Track>,
    #[serde(default)]
    pub last_position: f64,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            yt_dlp_path: default_yt_dlp_path(),
            youtube_proxy: String::new(),
            bilibili_cookie: String::new(),
            volume: default_volume(),
            play_mode: default_play_mode(),
            lyric_font_size: default_lyric_font_size(),
            lyric_color: default_lyric_color(),
            theme: default_theme(),
            youtube_browser_cookies: String::new(),
            recommend_keywords: default_recommend_keywords(),
            download_dir: String::new(),
            cache_ttl_hours: default_cache_ttl_hours(),
            search_history: Vec::new(),
            global_shortcuts_enabled: true,
            shortcut_play_pause: default_shortcut_play_pause(),
            shortcut_prev: default_shortcut_prev(),
            shortcut_next: default_shortcut_next(),
            shortcut_lyric: default_shortcut_lyric(),
            youtube_fallback_api: String::new(),
            youtube_auto_bili_fallback: true,
            startup_play_mode: default_startup_play_mode(),
            first_run_track_url: default_first_run_track_url(),
            first_run_played: false,
            last_track: None,
            last_position: 0.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: String,
    pub source: AudioSource,
    pub title: String,
    pub artist: String,
    #[serde(default)]
    pub duration: Option<f64>,
    #[serde(default)]
    pub cover: Option<String>,
    pub page_url: String,
    #[serde(default)]
    pub local_lrc_path: Option<String>,
    #[serde(default)]
    pub local_audio_path: Option<String>,
    #[serde(default)]
    pub badge: Option<String>,
    #[serde(default)]
    pub cid: Option<i64>,
    #[serde(default)]
    pub aid: Option<i64>,
    #[serde(default)]
    pub part_index: Option<u32>,
    #[serde(default)]
    pub page_count: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResultPage {
    pub tracks: Vec<Track>,
    pub page: u32,
    pub page_size: usize,
    pub has_more: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BiliPage {
    pub page: u32,
    pub cid: i64,
    pub part: String,
    pub duration: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BiliVideoPages {
    pub bvid: String,
    pub aid: i64,
    pub title: String,
    pub artist: String,
    pub cover: Option<String>,
    pub pages: Vec<BiliPage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedStream {
    pub playable_url: String,
    pub direct_url: String,
    pub from_cache: bool,
    pub is_local: bool,
    pub expires_in_secs: u64,
    pub track: Track,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricCandidate {
    pub id: String,
    pub source: String,
    pub title: String,
    pub artist: String,
    pub duration: Option<f64>,
    pub lrc: String,
    pub score: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricSearchResult {
    pub best: Option<LyricCandidate>,
    pub candidates: Vec<LyricCandidate>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricState {
    pub visible: bool,
    pub locked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricStylePayload {
    pub font_size: u16,
    pub color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BiliQrCode {
    pub url: String,
    pub qrcode_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BiliUserInfo {
    pub logged_in: bool,
    pub uname: String,
    pub face: String,
    pub mid: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BiliQrPollResult {
    pub code: i64,
    pub message: String,
    pub user: Option<BiliUserInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YtDeviceCode {
    pub device_code: String,
    pub user_code: String,
    pub verification_url: String,
    pub interval: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YtDevicePollResult {
    /// pending | approved | slow_down | error
    pub status: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YtOauthTokens {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YtCaptionTrack {
    pub language_code: String,
    pub name: String,
    pub base_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountStatus {
    pub bili: BiliUserInfo,
    pub youtube_has_cookies: bool,
    pub youtube_oauth_signed_in: bool,
    pub youtube_browser: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadItem {
    pub id: String,
    pub track: Track,
    /// queued | downloading | completed | failed
    pub status: String,
    pub progress: f32,
    pub speed: String,
    pub file_path: Option<String>,
    pub file_size: u64,
    pub error: Option<String>,
    pub created_at: u64,
}

#[derive(Debug, Clone)]
pub struct CachedAudio {
    pub direct_url: String,
    pub source: AudioSource,
    pub user_agent: Option<String>,
    pub expires_at: Instant,
}

pub struct TrayControls {
    pub now_playing: MenuItem<Wry>,
    pub toggle_play: MenuItem<Wry>,
    pub mute: CheckMenuItem<Wry>,
    pub mode_order: CheckMenuItem<Wry>,
    pub mode_loop: CheckMenuItem<Wry>,
    pub mode_shuffle: CheckMenuItem<Wry>,
}

pub struct AppState {
    pub settings: RwLock<AppSettings>,
    pub playlists: RwLock<Vec<Playlist>>,
    pub play_history: RwLock<Vec<Track>>,
    pub downloads: RwLock<Vec<DownloadItem>>,
    pub audio_cache: RwLock<HashMap<String, CachedAudio>>,
    pub seen_discover_ids: RwLock<HashSet<String>>,
    pub bili_user: RwLock<Option<BiliUserInfo>>,
    pub wbi_key_cache: RwLock<Option<(String, Instant)>>,
    pub yt_visitor_data: RwLock<Option<(String, Instant)>>,
    pub yt_captions_cache: RwLock<HashMap<String, Vec<YtCaptionTrack>>>,
    pub proxy_port: AtomicU16,
    pub proxy_token: String,
    pub lyric_locked: AtomicBool,
    pub data_dir: PathBuf,
    pub bili_client: reqwest::Client,
    pub yt_default_client: reqwest::Client,
    pub proxy_client_cache: RwLock<Option<(String, reqwest::Client)>>,
    pub bili_buvid: RwLock<Option<String>>,
    pub tray_lock_item: Mutex<Option<CheckMenuItem<Wry>>>,
    pub tray_controls: Mutex<Option<TrayControls>>,
}

pub fn normalize_proxy_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("socks5://") {
        format!("socks5h://{}", rest)
    } else if let Some(rest) = trimmed.strip_prefix("SOCKS5://") {
        format!("socks5h://{}", rest)
    } else {
        trimmed.to_string()
    }
}

impl AppState {
    pub async fn get_youtube_client(&self) -> Result<reqwest::Client, String> {
        let raw_proxy = self.settings.read().await.youtube_proxy.trim().to_string();
        if raw_proxy.is_empty() {
            return Ok(self.yt_default_client.clone());
        }

        let proxy_url = normalize_proxy_url(&raw_proxy);
        {
            let guard = self.proxy_client_cache.read().await;
            if let Some((cached_url, client)) = guard.as_ref() {
                if cached_url == &proxy_url {
                    return Ok(client.clone());
                }
            }
        }

        let proxy = reqwest::Proxy::all(&proxy_url)
            .map_err(|e| format!("代理地址无效：{}", e))?;
        let client = reqwest::Client::builder()
            .proxy(proxy)
            .build()
            .map_err(|e| format!("初始化代理客户端失败：{}", e))?;

        let mut guard = self.proxy_client_cache.write().await;
        *guard = Some((proxy_url, client.clone()));
        Ok(client)
    }

    pub fn build_proxy_stream_url_by_key(&self, cache_key: &str) -> String {
        let encoded_key =
            url::form_urlencoded::byte_serialize(cache_key.as_bytes()).collect::<String>();
        let port = self.proxy_port.load(Ordering::Relaxed);
        format!(
            "http://127.0.0.1:{}/stream?key={}&token={}",
            port, encoded_key, self.proxy_token
        )
    }

    pub fn build_local_stream_url(&self, path: &str) -> String {
        let encoded_path =
            url::form_urlencoded::byte_serialize(path.as_bytes()).collect::<String>();
        let port = self.proxy_port.load(Ordering::Relaxed);
        format!(
            "http://127.0.0.1:{}/local?path={}&token={}",
            port, encoded_path, self.proxy_token
        )
    }
}
