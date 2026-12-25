use std::fs;
use std::path::Path;
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, BufReader};
use uuid::Uuid;

use crate::ytdlp_config;
use crate::models::{AppState, AudioSource, DownloadItem, Track};
use crate::resolver::{apply_bilibili_headers, apply_youtube_auth_and_proxy, yt_dlp_command};
use crate::storage;

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => ' ',
            _ => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    let truncated: String = trimmed.chars().take(80).collect();
    if truncated.is_empty() {
        "soundsail_audio".to_string()
    } else {
        truncated
    }
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub async fn start_download(
    app: AppHandle,
    state: Arc<AppState>,
    track: Track,
    lrc_text: Option<String>,
) -> Result<DownloadItem, String> {
    {
        let guard = state.downloads.read().await;
        if guard.iter().any(|d| {
            d.track.id == track.id && (d.status == "downloading" || d.status == "queued")
        }) {
            return Err("该曲目正在下载中".to_string());
        }
    }

    let id = Uuid::new_v4().to_string();
    let item = DownloadItem {
        id: id.clone(),
        track: track.clone(),
        status: "downloading".to_string(),
        progress: 0.0,
        speed: String::new(),
        file_path: None,
        file_size: 0,
        error: None,
        created_at: now_unix(),
    };

    {
        let mut guard = state.downloads.write().await;
        guard.insert(0, item.clone());
        let _ = storage::save_downloads(&state.data_dir, &guard);
    }
    let _ = app.emit("download-updated", &item);

    let state_bg = Arc::clone(&state);
    let app_bg = app.clone();
    tokio::spawn(async move {
        if let Err(err) = run_download_task(&app_bg, &state_bg, &id, track, lrc_text).await {
            update_item_failed(&app_bg, &state_bg, &id, err).await;
        }
    });

    Ok(item)
}

async fn run_download_task(
    app: &AppHandle,
    state: &AppState,
    id: &str,
    track: Track,
    lrc_text: Option<String>,
) -> Result<(), String> {
    let settings = state.settings.read().await.clone();
    let out_dir = storage::resolve_download_dir(&state.data_dir, &settings.download_dir);
    fs::create_dir_all(&out_dir).map_err(|e| format!("创建下载目录失败：{}", e))?;

    let base_name = sanitize_filename(&format!("{} - {}", track.artist, track.title));
    let output_tpl = out_dir.join(format!("{}.%(ext)s", base_name));

    let (bin, _) = ytdlp_config::resolve_executable(state, Some(&settings.yt_dlp_path)).await?;
    let mut cmd = yt_dlp_command(&bin);
    cmd.args([
        "-f",
        "bestaudio[ext=m4a]/bestaudio[ext=webm]/bestaudio",
        "--no-playlist",
        "--no-warnings",
        "--newline",
        "--progress-template",
        "download:SS_PROG|%(progress._percent_str)s|%(progress._speed_str)s",
        "--print",
        "after_move:SS_FILE|%(filepath)s",
        "-o",
        &output_tpl.to_string_lossy(),
    ]);

    match track.source {
        AudioSource::Bilibili => apply_bilibili_headers(&mut cmd, &settings),
        AudioSource::Youtube => apply_youtube_auth_and_proxy(&mut cmd, state, &settings, false),
    }
    cmd.arg(&track.page_url);
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("启动下载进程失败：{}", e))?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "无法读取下载输出".to_string())?;
    let stderr = child.stderr.take();

    let stderr_task = tokio::spawn(async move {
        let mut buf = String::new();
        if let Some(se) = stderr {
            let mut reader = BufReader::new(se).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                if !buf.is_empty() {
                    buf.push('\n');
                }
                buf.push_str(&line);
            }
        }
        buf
    });

    let mut reader = BufReader::new(stdout).lines();
    let mut final_file: Option<String> = None;
    let mut last_emit = Instant::now() - Duration::from_secs(1);

    while let Ok(Some(line)) = reader.next_line().await {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("SS_PROG|") {
            let mut parts = rest.splitn(2, '|');
            let pct_raw = parts.next().unwrap_or("").trim().trim_end_matches('%');
            let speed_raw = parts.next().unwrap_or("").trim().to_string();
            let pct = pct_raw.parse::<f32>().unwrap_or(0.0).clamp(0.0, 99.9);

            if last_emit.elapsed() >= Duration::from_millis(280) {
                last_emit = Instant::now();
                let mut guard = state.downloads.write().await;
                if let Some(item) = guard.iter_mut().find(|d| d.id == id) {
                    item.progress = pct;
                    item.speed = if speed_raw == "NA" || speed_raw == "Unknown B/s" {
                        String::new()
                    } else {
                        speed_raw
                    };
                    let _ = app.emit("download-updated", item.clone());
                }
            }
        } else if let Some(fp) = trimmed.strip_prefix("SS_FILE|") {
            let clean = fp.trim();
            if !clean.is_empty() {
                final_file = Some(clean.to_string());
            }
        }
    }

    let status = child
        .wait()
        .await
        .map_err(|e| format!("等待下载完成失败：{}", e))?;
    let stderr_text = stderr_task.await.unwrap_or_default();

    if !status.success() {
        let msg = if stderr_text.trim().is_empty() {
            "下载失败，请检查网络、登录态或磁盘空间".to_string()
        } else {
            stderr_text.lines().last().unwrap_or("下载失败").to_string()
        };
        return Err(msg);
    }

    let file_path = final_file.ok_or_else(|| "下载已结束，但未定位到输出文件".to_string())?;
    let file_size = fs::metadata(&file_path).map(|m| m.len()).unwrap_or(0);

    // Save matching LRC alongside audio file if provided
    let mut saved_lrc_path: Option<String> = None;
    if let Some(lrc) = lrc_text.as_deref() {
        let trimmed = lrc.trim();
        if !trimmed.is_empty() {
            let lrc_path = Path::new(&file_path).with_extension("lrc");
            if fs::write(&lrc_path, trimmed).is_ok() {
                saved_lrc_path = Some(lrc_path.to_string_lossy().to_string());
            }
        }
    }

    let updated_opt = {
        let mut guard = state.downloads.write().await;
        let out = if let Some(item) = guard.iter_mut().find(|d| d.id == id) {
            item.status = "completed".to_string();
            item.progress = 100.0;
            item.speed = String::new();
            item.file_path = Some(file_path.clone());
            item.file_size = file_size;
            item.error = None;
            item.track.local_audio_path = Some(file_path.clone());
            if let Some(lp) = &saved_lrc_path {
                item.track.local_lrc_path = Some(lp.clone());
            }
            Some(item.clone())
        } else {
            None
        };
        let _ = storage::save_downloads(&state.data_dir, &guard);
        out
    };

    // Sync local_audio_path into playlists
    {
        let mut playlists = state.playlists.write().await;
        let mut changed = false;
        for pl in playlists.iter_mut() {
            for t in pl.tracks.iter_mut() {
                if t.id == track.id {
                    t.local_audio_path = Some(file_path.clone());
                    if t.local_lrc_path.is_none() {
                        t.local_lrc_path = saved_lrc_path.clone();
                    }
                    changed = true;
                }
            }
        }
        if changed {
            let _ = storage::save_playlists(&state.data_dir, &playlists);
        }
    }

    if let Some(updated) = updated_opt {
        let _ = app.emit("download-updated", updated);
    }

    Ok(())
}

async fn update_item_failed(app: &AppHandle, state: &AppState, id: &str, err: String) {
    let mut guard = state.downloads.write().await;
    let updated = if let Some(item) = guard.iter_mut().find(|d| d.id == id) {
        item.status = "failed".to_string();
        item.speed = String::new();
        item.error = Some(err);
        Some(item.clone())
    } else {
        None
    };
    let _ = storage::save_downloads(&state.data_dir, &guard);
    if let Some(u) = updated {
        let _ = app.emit("download-updated", u);
    }
}

pub async fn get_downloads(state: &AppState) -> Vec<DownloadItem> {
    state.downloads.read().await.clone()
}

pub async fn delete_download(
    state: &AppState,
    id: &str,
    delete_file: bool,
) -> Result<Vec<DownloadItem>, String> {
    let removed_path: Option<(String, Option<String>)> = {
        let mut guard = state.downloads.write().await;
        let found = guard
            .iter()
            .find(|d| d.id == id)
            .map(|d| (d.track.id.clone(), d.file_path.clone()));
        guard.retain(|d| d.id != id);
        storage::save_downloads(&state.data_dir, &guard)?;
        found
    };

    if delete_file {
        if let Some((track_id, Some(fp))) = removed_path {
            let p = Path::new(&fp);
            if p.exists() {
                let _ = fs::remove_file(p);
            }
            let lrc_p = p.with_extension("lrc");
            if lrc_p.exists() {
                let _ = fs::remove_file(lrc_p);
            }
            let mut playlists = state.playlists.write().await;
            let mut changed = false;
            for pl in playlists.iter_mut() {
                for t in pl.tracks.iter_mut() {
                    if t.id == track_id && t.local_audio_path.as_deref() == Some(fp.as_str()) {
                        t.local_audio_path = None;
                        changed = true;
                    }
                }
            }
            if changed {
                let _ = storage::save_playlists(&state.data_dir, &playlists);
            }
        }
    }

    Ok(state.downloads.read().await.clone())
}

pub async fn clear_completed_downloads(state: &AppState) -> Result<Vec<DownloadItem>, String> {
    let mut guard = state.downloads.write().await;
    guard.retain(|d| d.status != "completed" && d.status != "failed");
    storage::save_downloads(&state.data_dir, &guard)?;
    Ok(guard.clone())
}

pub async fn open_download_folder(
    state: &AppState,
    file_path: Option<String>,
) -> Result<(), String> {
    let settings = state.settings.read().await.clone();
    let default_dir = storage::resolve_download_dir(&state.data_dir, &settings.download_dir);
    let _ = fs::create_dir_all(&default_dir);

    #[cfg(target_os = "windows")]
    {
        if let Some(fp) = file_path.filter(|s| Path::new(s).exists()) {
            std::process::Command::new("explorer")
                .arg(format!("/select,{}", fp))
                .spawn()
                .map_err(|e| format!("打开文件夹失败：{}", e))?;
        } else {
            std::process::Command::new("explorer")
                .arg(&default_dir)
                .spawn()
                .map_err(|e| format!("打开文件夹失败：{}", e))?;
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(fp) = file_path.filter(|s| Path::new(s).exists()) {
            std::process::Command::new("open")
                .args(["-R", &fp])
                .spawn()
                .map_err(|e| format!("打开文件夹失败：{}", e))?;
        } else {
            std::process::Command::new("open")
                .arg(&default_dir)
                .spawn()
                .map_err(|e| format!("打开文件夹失败：{}", e))?;
        }
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        let _ = file_path;
        std::process::Command::new("xdg-open")
            .arg(&default_dir)
            .spawn()
            .map_err(|e| format!("打开文件夹失败：{}", e))?;
    }
    Ok(())
}
