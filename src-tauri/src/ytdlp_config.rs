use std::fs;
use std::path::{Path, PathBuf};

use tauri::{AppHandle, Emitter};

use crate::models::AppState;
use crate::storage;

#[cfg(target_os = "windows")]
const YTDLP_BIN_NAME: &str = "yt-dlp.exe";
#[cfg(target_os = "macos")]
const YTDLP_BIN_NAME: &str = "yt-dlp_macos";
#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
const YTDLP_BIN_NAME: &str = "yt-dlp";

#[cfg(target_os = "windows")]
const YTDLP_RELEASE_URL: &str =
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";
#[cfg(target_os = "macos")]
const YTDLP_RELEASE_URL: &str =
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_macos";
#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
const YTDLP_RELEASE_URL: &str =
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp";

fn candidate_paths(state: &AppState, override_path: Option<&str>) -> Vec<PathBuf> {
    let mut out = Vec::new();

    if let Some(p) = override_path.map(str::trim).filter(|s| {
        !s.is_empty()
            && !s.eq_ignore_ascii_case("auto")
            && !s.eq_ignore_ascii_case("builtin")
            && !s.eq_ignore_ascii_case("yt-dlp")
    }) {
        out.push(PathBuf::from(p));
    }

    // 1. Alongside SoundSail executable
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            out.push(dir.join(YTDLP_BIN_NAME));
            if YTDLP_BIN_NAME != "yt-dlp" {
                out.push(dir.join("yt-dlp"));
            }
        }
    }

    // 2. App data directory bin/
    out.push(state.data_dir.join("bin").join(YTDLP_BIN_NAME));

    // 3. Project/local resources directory (preserves user's existing local file)
    if let Ok(cwd) = std::env::current_dir() {
        out.push(cwd.join("src-tauri").join("resources").join(YTDLP_BIN_NAME));
        out.push(cwd.join("resources").join(YTDLP_BIN_NAME));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            out.push(dir.join("resources").join(YTDLP_BIN_NAME));
        }
    }

    out
}

pub async fn resolve_executable(
    state: &AppState,
    override_path: Option<&str>,
) -> Result<(String, String), String> {
    let configured = match override_path {
        Some(p) => p.trim().to_string(),
        None => state.settings.read().await.yt_dlp_path.trim().to_string(),
    };

    // Direct custom file path check first
    if !configured.is_empty()
        && !configured.eq_ignore_ascii_case("auto")
        && !configured.eq_ignore_ascii_case("builtin")
        && !configured.eq_ignore_ascii_case("yt-dlp")
    {
        let p = Path::new(&configured);
        if p.is_file() {
            return Ok((configured, "自定义路径".to_string()));
        }
        return Err(format!(
            "指定的 yt-dlp.exe 不存在：{}。请在设置中修改路径或点击「下载 yt-dlp.exe」",
            configured
        ));
    }

    // Probe known local directories automatically
    for cand in candidate_paths(state, Some(&configured)) {
        if cand.is_file() {
            let label = if cand.starts_with(state.data_dir.join("bin")) {
                "本地下载目录".to_string()
            } else {
                "自动探测".to_string()
            };
            return Ok((cand.to_string_lossy().to_string(), label));
        }
    }

    // Finally fall back to PATH lookup
    Ok(("yt-dlp".to_string(), "系统 PATH".to_string()))
}

pub async fn download_yt_dlp(app: &AppHandle, state: &AppState) -> Result<String, String> {
    let bin_dir = state.data_dir.join("bin");
    fs::create_dir_all(&bin_dir).map_err(|e| format!("创建目录失败：{}", e))?;
    let target_path = bin_dir.join(YTDLP_BIN_NAME);
    let tmp_path = bin_dir.join(format!("{}.download", YTDLP_BIN_NAME));

    let _ = app.emit(
        "ytdlp-download-status",
        format!("正在连接 GitHub 下载最新 {}...", YTDLP_BIN_NAME),
    );

    // Try configured/system proxy client first, then fall back to direct client
    let client = state
        .get_youtube_client()
        .await
        .unwrap_or_else(|_| state.yt_default_client.clone());

    let resp = match client.get(YTDLP_RELEASE_URL).send().await {
        Ok(r) if r.status().is_success() => r,
        _ => state
            .bili_client
            .get(YTDLP_RELEASE_URL)
            .send()
            .await
            .map_err(|e| format!("下载 {} 失败：{}", YTDLP_BIN_NAME, e))?,
    };

    if !resp.status().is_success() {
        return Err(format!("下载返回异常状态码：{}", resp.status().as_u16()));
    }

    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("读取下载内容失败：{}", e))?;
    if bytes.len() < 1_000_000 {
        return Err("下载文件大小异常，请检查网络或代理后重试".to_string());
    }

    fs::write(&tmp_path, &bytes).map_err(|e| format!("写入临时文件失败：{}", e))?;
    if target_path.exists() {
        let _ = fs::remove_file(&target_path);
    }
    fs::rename(&tmp_path, &target_path)
        .map_err(|e| format!("保存 {} 失败：{}", YTDLP_BIN_NAME, e))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(mut perms) = fs::metadata(&target_path).map(|m| m.permissions()) {
            perms.set_mode(0o755);
            let _ = fs::set_permissions(&target_path, perms);
        }
    }

    let path_str = target_path.to_string_lossy().to_string();
    {
        let mut settings = state.settings.write().await;
        settings.yt_dlp_path = path_str.clone();
        storage::save_settings(&state.data_dir, &settings)?;
    }

    let _ = app.emit("ytdlp-download-status", "下载完成");
    Ok(path_str)
}
