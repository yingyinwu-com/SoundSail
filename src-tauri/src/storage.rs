use std::fs;
use std::path::{Path, PathBuf};

use serde::{de::DeserializeOwned, Serialize};

use crate::models::{AppSettings, DownloadItem, Playlist, Track};

fn settings_path(data_dir: &Path) -> PathBuf {
    data_dir.join("settings.json")
}

fn playlists_path(data_dir: &Path) -> PathBuf {
    data_dir.join("playlists.json")
}

fn downloads_path(data_dir: &Path) -> PathBuf {
    data_dir.join("downloads.json")
}

fn history_path(data_dir: &Path) -> PathBuf {
    data_dir.join("history.json")
}

pub fn youtube_cookies_file(data_dir: &Path) -> PathBuf {
    data_dir.join("youtube_cookies.txt")
}

pub fn resolve_download_dir(data_dir: &Path, configured: &str) -> PathBuf {
    let trimmed = configured.trim();
    if trimmed.is_empty() {
        data_dir.join("downloads")
    } else {
        PathBuf::from(trimmed)
    }
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建数据目录失败：{}", e))?;
    }
    let content = serde_json::to_string_pretty(value)
        .map_err(|e| format!("序列化数据失败：{}", e))?;
    let tmp_path = path.with_extension("json.tmp");
    fs::write(&tmp_path, content).map_err(|e| format!("写入临时文件失败：{}", e))?;
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp_path, path).map_err(|e| format!("保存数据文件失败：{}", e))?;
    Ok(())
}

pub fn load_settings(data_dir: &Path) -> AppSettings {
    read_json(&settings_path(data_dir)).unwrap_or_default()
}

pub fn save_settings(data_dir: &Path, settings: &AppSettings) -> Result<(), String> {
    write_json_atomic(&settings_path(data_dir), settings)
}

pub fn load_playlists(data_dir: &Path) -> Vec<Playlist> {
    let path = playlists_path(data_dir);
    if let Some(list) = read_json::<Vec<Playlist>>(&path) {
        if !list.is_empty() {
            return list;
        }
    }
    let defaults = vec![Playlist {
        id: "favorites".to_string(),
        name: "我喜欢的音乐".to_string(),
        tracks: Vec::new(),
    }];
    let _ = write_json_atomic(&path, &defaults);
    defaults
}

pub fn save_playlists(data_dir: &Path, playlists: &[Playlist]) -> Result<(), String> {
    write_json_atomic(&playlists_path(data_dir), &playlists)
}

pub fn load_downloads(data_dir: &Path) -> Vec<DownloadItem> {
    let mut items: Vec<DownloadItem> = read_json(&downloads_path(data_dir)).unwrap_or_default();
    let mut changed = false;
    for item in &mut items {
        if item.status == "downloading" || item.status == "queued" {
            item.status = "failed".to_string();
            item.speed = String::new();
            item.error = Some("上次未完成".to_string());
            changed = true;
        }
    }
    if changed {
        let _ = save_downloads(data_dir, &items);
    }
    items
}

pub fn save_downloads(data_dir: &Path, items: &[DownloadItem]) -> Result<(), String> {
    write_json_atomic(&downloads_path(data_dir), &items)
}

pub fn load_history(data_dir: &Path) -> Vec<Track> {
    read_json(&history_path(data_dir)).unwrap_or_default()
}

pub fn save_history(data_dir: &Path, history: &[Track]) -> Result<(), String> {
    write_json_atomic(&history_path(data_dir), &history)
}
