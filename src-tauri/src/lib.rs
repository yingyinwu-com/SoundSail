mod auth;
mod bili_wbi;
mod discover;
mod downloader;
mod lyrics;
mod models;
mod playlist_import;
mod proxy;
mod resolver;
mod shortcuts;
mod storage;
mod tray;
mod yt_innertube;
mod ytdlp_config;

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::{Arc, Mutex};

use models::{
    AccountStatus, AppSettings, AppState, AudioSource, BiliQrCode, BiliQrPollResult, BiliUserInfo,
    BiliVideoPages, DownloadItem, LyricSearchResult, LyricState, LyricStylePayload, Playlist,
    ResolvedStream, SearchResultPage, Track, YtDeviceCode, YtDevicePollResult,
};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tokio::sync::RwLock;
use uuid::Uuid;

#[tauri::command]
async fn get_settings(state: State<'_, Arc<AppState>>) -> Result<AppSettings, String> {
    Ok(state.settings.read().await.clone())
}

#[tauri::command]
async fn save_settings(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    settings: AppSettings,
) -> Result<(), String> {
    let prev_cookie = state.settings.read().await.bilibili_cookie.clone();
    let prev_proxy = state.settings.read().await.youtube_proxy.clone();
    let prev_browser = state.settings.read().await.youtube_browser_cookies.clone();
    let prev_fallback_api = state.settings.read().await.youtube_fallback_api.clone();

    // bilibili_cookie 仅允许通过专用账号接口修改，防止普通设置保存覆盖清空登录态
    let mut next_settings = settings;
    next_settings.bilibili_cookie = prev_cookie.clone();

    storage::save_settings(&state.data_dir, &next_settings)?;
    *state.settings.write().await = next_settings.clone();

    if prev_proxy != next_settings.youtube_proxy {
        *state.proxy_client_cache.write().await = None;
        state.audio_cache.write().await.clear();
    }
    if prev_browser != next_settings.youtube_browser_cookies
        || prev_fallback_api != next_settings.youtube_fallback_api
    {
        state.audio_cache.write().await.clear();
    }

    shortcuts::apply_global_shortcuts(&app, &next_settings);

    let _ = app.emit_to(
        "lyric",
        "lyric-style-changed",
        LyricStylePayload {
            font_size: next_settings.lyric_font_size,
            color: next_settings.lyric_color,
        },
    );
    Ok(())
}

#[tauri::command]
async fn get_playlists(state: State<'_, Arc<AppState>>) -> Result<Vec<Playlist>, String> {
    Ok(state.playlists.read().await.clone())
}

#[tauri::command]
async fn save_playlists(
    state: State<'_, Arc<AppState>>,
    playlists: Vec<Playlist>,
) -> Result<(), String> {
    storage::save_playlists(&state.data_dir, &playlists)?;
    *state.playlists.write().await = playlists;
    Ok(())
}

#[tauri::command]
async fn check_yt_dlp(state: State<'_, Arc<AppState>>, path: String) -> Result<String, String> {
    resolver::check_yt_dlp(state.inner(), &path).await
}

#[tauri::command]
async fn download_yt_dlp(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<String, String> {
    ytdlp_config::download_yt_dlp(&app, state.inner()).await
}

#[tauri::command]
async fn update_yt_dlp(state: State<'_, Arc<AppState>>) -> Result<String, String> {
    resolver::update_local_yt_dlp(state.inner()).await
}

#[tauri::command]
async fn search_tracks(
    state: State<'_, Arc<AppState>>,
    query: String,
    source: AudioSource,
) -> Result<Vec<Track>, String> {
    resolver::search_tracks(Arc::clone(state.inner()), query, source).await
}

#[tauri::command]
async fn search_tracks_paged(
    state: State<'_, Arc<AppState>>,
    query: String,
    source: AudioSource,
    page: Option<u32>,
    sort: Option<String>,
    duration_filter: Option<String>,
) -> Result<SearchResultPage, String> {
    resolver::search_tracks_paged(
        Arc::clone(state.inner()),
        query,
        source,
        page.unwrap_or(1),
        sort.unwrap_or_else(|| "relevance".to_string()),
        duration_filter.unwrap_or_else(|| "all".to_string()),
    )
    .await
}

#[tauri::command]
async fn get_bili_pages(
    state: State<'_, Arc<AppState>>,
    bvid: String,
) -> Result<BiliVideoPages, String> {
    bili_wbi::get_bili_view_detail(state.inner(), &bvid).await
}

#[tauri::command]
async fn import_external_playlist(
    state: State<'_, Arc<AppState>>,
    input: String,
    prefer_source: AudioSource,
) -> Result<Playlist, String> {
    playlist_import::import_external_playlist(Arc::clone(state.inner()), input, prefer_source).await
}

#[tauri::command]
async fn match_track_candidates(
    state: State<'_, Arc<AppState>>,
    title: String,
    artist: String,
    duration: Option<f64>,
    source: AudioSource,
) -> Result<Vec<Track>, String> {
    playlist_import::match_track_candidates(
        Arc::clone(state.inner()),
        title,
        artist,
        duration,
        source,
    )
    .await
}

#[tauri::command]
async fn auto_match_track(
    state: State<'_, Arc<AppState>>,
    track: Track,
    prefer_source: AudioSource,
) -> Result<Track, String> {
    playlist_import::auto_match_track(Arc::clone(state.inner()), track, prefer_source).await
}

#[tauri::command]
async fn fetch_discover(
    state: State<'_, Arc<AppState>>,
    source: AudioSource,
    category: String,
    refresh: bool,
) -> Result<Vec<Track>, String> {
    discover::fetch_discover(Arc::clone(state.inner()), source, category, refresh).await
}

#[tauri::command]
async fn fetch_roam(
    state: State<'_, Arc<AppState>>,
    source: AudioSource,
    scene: String,
) -> Result<Vec<Track>, String> {
    discover::fetch_roam_tracks(Arc::clone(state.inner()), source, scene).await
}

#[tauri::command]
async fn fetch_chart(
    state: State<'_, Arc<AppState>>,
    source: AudioSource,
    chart_id: String,
) -> Result<Vec<Track>, String> {
    discover::fetch_chart_tracks(Arc::clone(state.inner()), source, chart_id).await
}

#[tauri::command]
async fn get_play_history(state: State<'_, Arc<AppState>>) -> Result<Vec<Track>, String> {
    Ok(state.play_history.read().await.clone())
}

#[tauri::command]
async fn record_play_history(
    state: State<'_, Arc<AppState>>,
    track: Track,
) -> Result<Vec<Track>, String> {
    let mut history = state.play_history.write().await;
    history.retain(|t| t.id != track.id);
    history.insert(0, track);
    if history.len() > 100 {
        history.truncate(100);
    }
    storage::save_history(&state.data_dir, &history)?;
    Ok(history.clone())
}

#[tauri::command]
async fn remove_history_item(
    state: State<'_, Arc<AppState>>,
    track_id: String,
) -> Result<Vec<Track>, String> {
    let mut history = state.play_history.write().await;
    history.retain(|t| t.id != track_id);
    storage::save_history(&state.data_dir, &history)?;
    Ok(history.clone())
}

#[tauri::command]
async fn clear_play_history(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let mut history = state.play_history.write().await;
    history.clear();
    storage::save_history(&state.data_dir, &history)?;
    Ok(())
}

#[tauri::command]
async fn resolve_audio(
    state: State<'_, Arc<AppState>>,
    track: Track,
    force_refresh: Option<bool>,
) -> Result<ResolvedStream, String> {
    resolver::resolve_audio(Arc::clone(state.inner()), track, force_refresh.unwrap_or(false)).await
}

#[tauri::command]
async fn clear_audio_cache(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    resolver::clear_audio_cache(state.inner()).await;
    Ok(())
}

#[tauri::command]
async fn get_cache_count(state: State<'_, Arc<AppState>>) -> Result<usize, String> {
    Ok(resolver::get_cache_count(state.inner()).await)
}

#[tauri::command]
async fn fetch_auto_lyrics(
    state: State<'_, Arc<AppState>>,
    title: String,
    artist: String,
    duration: Option<f64>,
    bvid: Option<String>,
    aid: Option<i64>,
    cid: Option<i64>,
    yt_video_id: Option<String>,
) -> Result<LyricSearchResult, String> {
    lyrics::fetch_auto_lyrics(state.inner(), &title, &artist, duration, bvid, aid, cid, yt_video_id)
        .await
}

#[tauri::command]
async fn search_manual_lyrics(
    state: State<'_, Arc<AppState>>,
    keyword: String,
    duration: Option<f64>,
) -> Result<LyricSearchResult, String> {
    lyrics::search_manual_lyrics(state.inner(), &keyword, duration).await
}

#[tauri::command]
fn read_local_lrc(path: String) -> Result<String, String> {
    lyrics::read_local_lrc(&path)
}

#[tauri::command]
async fn bili_qr_generate(state: State<'_, Arc<AppState>>) -> Result<BiliQrCode, String> {
    auth::bili_qr_generate(state.inner()).await
}

#[tauri::command]
async fn bili_qr_poll(
    state: State<'_, Arc<AppState>>,
    qrcode_key: String,
) -> Result<BiliQrPollResult, String> {
    auth::bili_qr_poll(Arc::clone(state.inner()), &qrcode_key).await
}

#[tauri::command]
async fn open_bili_login_window(app: AppHandle) -> Result<(), String> {
    auth::open_bili_login_window(&app)
}

#[tauri::command]
async fn sync_bili_login_cookies(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<BiliUserInfo, String> {
    auth::sync_bili_login_cookies(&app, state.inner()).await
}

#[tauri::command]
async fn import_bili_browser_cookies(
    state: State<'_, Arc<AppState>>,
    browser: String,
) -> Result<BiliUserInfo, String> {
    auth::import_bili_browser_cookies(state.inner(), &browser).await
}

#[tauri::command]
async fn bili_logout(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    auth::bili_logout(state.inner()).await
}

#[tauri::command]
async fn save_bili_cookie(
    state: State<'_, Arc<AppState>>,
    cookie: String,
) -> Result<BiliUserInfo, String> {
    auth::save_manual_bili_cookie(state.inner(), cookie).await
}

#[tauri::command]
async fn yt_device_start(state: State<'_, Arc<AppState>>) -> Result<YtDeviceCode, String> {
    yt_innertube::yt_device_start(state.inner()).await
}

#[tauri::command]
async fn yt_device_poll(
    state: State<'_, Arc<AppState>>,
    device_code: String,
) -> Result<YtDevicePollResult, String> {
    yt_innertube::yt_device_poll(state.inner(), &device_code).await
}

#[tauri::command]
fn open_external_url(url: String) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", &url])
            .spawn()
            .map_err(|e| format!("打开浏览器失败：{}", e))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&url)
            .spawn()
            .map_err(|e| format!("打开浏览器失败：{}", e))?;
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(&url)
            .spawn()
            .map_err(|e| format!("打开浏览器失败：{}", e))?;
    }
    Ok(())
}

#[tauri::command]
async fn open_youtube_login_window(app: AppHandle) -> Result<(), String> {
    auth::open_youtube_login_window(&app)
}

#[tauri::command]
async fn sync_youtube_login_cookies(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<bool, String> {
    auth::sync_youtube_login_cookies(&app, state.inner()).await
}

#[tauri::command]
async fn youtube_logout(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    auth::youtube_logout(state.inner()).await
}

#[tauri::command]
async fn get_account_status(state: State<'_, Arc<AppState>>) -> Result<AccountStatus, String> {
    Ok(auth::get_account_status(state.inner()).await)
}

#[tauri::command]
async fn start_download(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    track: Track,
    lrc_text: Option<String>,
) -> Result<DownloadItem, String> {
    downloader::start_download(app, Arc::clone(state.inner()), track, lrc_text).await
}

#[tauri::command]
async fn get_downloads(state: State<'_, Arc<AppState>>) -> Result<Vec<DownloadItem>, String> {
    Ok(downloader::get_downloads(state.inner()).await)
}

#[tauri::command]
async fn delete_download(
    state: State<'_, Arc<AppState>>,
    id: String,
    delete_file: bool,
) -> Result<Vec<DownloadItem>, String> {
    downloader::delete_download(state.inner(), &id, delete_file).await
}

#[tauri::command]
async fn clear_completed_downloads(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<DownloadItem>, String> {
    downloader::clear_completed_downloads(state.inner()).await
}

#[tauri::command]
async fn open_download_folder(
    state: State<'_, Arc<AppState>>,
    file_path: Option<String>,
) -> Result<(), String> {
    downloader::open_download_folder(state.inner(), file_path).await
}

#[tauri::command]
fn toggle_lyric_window(app: AppHandle) -> Result<bool, String> {
    tray::toggle_lyric_window_inner(&app)
}

#[tauri::command]
fn set_lyric_locked(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    locked: bool,
) -> Result<bool, String> {
    tray::set_lyric_locked_inner(&app, state.inner(), locked)
}

#[tauri::command]
fn get_lyric_state(app: AppHandle, state: State<'_, Arc<AppState>>) -> LyricState {
    tray::get_lyric_state_inner(&app, state.inner())
}

#[tauri::command]
fn update_tray_status(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    title: String,
    artist: String,
    playing: bool,
    muted: bool,
    play_mode: String,
) {
    tray::update_tray_status_inner(&app, state.inner(), &title, &artist, playing, muted, &play_mode);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .expect("failed to resolve app data directory");
            let settings = storage::load_settings(&data_dir);
            let playlists = storage::load_playlists(&data_dir);
            let play_history = storage::load_history(&data_dir);
            let downloads = storage::load_downloads(&data_dir);

            let bili_client = reqwest::Client::builder()
                .no_proxy()
                .build()
                .expect("failed to build Bilibili HTTP client");

            let yt_default_client = reqwest::Client::builder()
                .build()
                .expect("failed to build YouTube HTTP client");

            let proxy_token = Uuid::new_v4().to_string();
            let state = Arc::new(AppState {
                settings: RwLock::new(settings.clone()),
                playlists: RwLock::new(playlists),
                play_history: RwLock::new(play_history),
                downloads: RwLock::new(downloads),
                audio_cache: RwLock::new(HashMap::new()),
                seen_discover_ids: RwLock::new(HashSet::new()),
                bili_user: RwLock::new(None),
                wbi_key_cache: RwLock::new(None),
                yt_visitor_data: RwLock::new(None),
                yt_captions_cache: RwLock::new(HashMap::new()),
                proxy_port: AtomicU16::new(0),
                proxy_token,
                lyric_locked: AtomicBool::new(false),
                data_dir,
                bili_client,
                yt_default_client,
                proxy_client_cache: RwLock::new(None),
                bili_buvid: RwLock::new(None),
                tray_lock_item: Mutex::new(None),
                tray_controls: Mutex::new(None),
            });

            // 必须在任何异步服务或窗口调用前立即托管状态，避免启动瞬间命令报错 state not managed
            app.manage(Arc::clone(&state));

            let port = tauri::async_runtime::block_on(proxy::start_proxy_server(Arc::clone(&state)))
                .expect("failed to start local audio proxy");
            state.proxy_port.store(port, Ordering::Relaxed);

            tray::setup_tray(app.handle(), &state).expect("failed to setup system tray");
            shortcuts::apply_global_shortcuts(app.handle(), &settings);

            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            save_settings,
            get_playlists,
            save_playlists,
            check_yt_dlp,
            download_yt_dlp,
            update_yt_dlp,
            search_tracks,
            search_tracks_paged,
            get_bili_pages,
            import_external_playlist,
            match_track_candidates,
            auto_match_track,
            fetch_discover,
            fetch_roam,
            fetch_chart,
            get_play_history,
            record_play_history,
            remove_history_item,
            clear_play_history,
            resolve_audio,
            clear_audio_cache,
            get_cache_count,
            fetch_auto_lyrics,
            search_manual_lyrics,
            read_local_lrc,
            bili_qr_generate,
            bili_qr_poll,
            open_bili_login_window,
            sync_bili_login_cookies,
            import_bili_browser_cookies,
            bili_logout,
            save_bili_cookie,
            yt_device_start,
            yt_device_poll,
            open_external_url,
            open_youtube_login_window,
            sync_youtube_login_cookies,
            youtube_logout,
            get_account_status,
            start_download,
            get_downloads,
            delete_download,
            clear_completed_downloads,
            open_download_folder,
            toggle_lyric_window,
            set_lyric_locked,
            get_lyric_state,
            update_tray_status,
        ])
        .run(tauri::generate_context!())
        .expect("error while running SoundSail");
}
