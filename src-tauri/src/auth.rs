use std::collections::HashMap;
use std::fs;
use std::sync::Arc;

use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, Url, WebviewUrl, WebviewWindowBuilder};

use crate::models::{AccountStatus, AppState, BiliQrCode, BiliQrPollResult, BiliUserInfo};
use crate::proxy::DEFAULT_USER_AGENT;
use crate::resolver::yt_dlp_command;
use crate::storage;
use crate::yt_innertube;
use crate::ytdlp_config;

const BILI_LOGIN_LABEL: &str = "bili-login";
const BILI_LOGIN_URL: &str = "https://passport.bilibili.com/login";
const YT_LOGIN_LABEL: &str = "yt-login";
const YT_LOGIN_URL: &str =
    "https://accounts.google.com/ServiceLogin?service=youtube&continue=https%3A%2F%2Fwww.youtube.com%2F";

pub async fn bili_qr_generate(state: &AppState) -> Result<BiliQrCode, String> {
    let resp = state
        .bili_client
        .get("https://passport.bilibili.com/x/passport-login/web/qrcode/generate")
        .header("User-Agent", DEFAULT_USER_AGENT)
        .header("Referer", "https://www.bilibili.com/")
        .send()
        .await
        .map_err(|e| format!("获取 B站登录二维码失败：{}", e))?;
    let json: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析二维码响应失败：{}", e))?;

    if json.get("code").and_then(|v| v.as_i64()) != Some(0) {
        return Err(json
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("B站返回二维码异常")
            .to_string());
    }
    let data = json.get("data").ok_or("缺少二维码数据")?;
    Ok(BiliQrCode {
        url: data
            .get("url")
            .and_then(|v| v.as_str())
            .ok_or("缺少二维码链接")?
            .to_string(),
        qrcode_key: data
            .get("qrcode_key")
            .and_then(|v| v.as_str())
            .ok_or("缺少 qrcode_key")?
            .to_string(),
    })
}

pub async fn bili_qr_poll(
    state: Arc<AppState>,
    qrcode_key: &str,
) -> Result<BiliQrPollResult, String> {
    let api_url = format!(
        "https://passport.bilibili.com/x/passport-login/web/qrcode/poll?qrcode_key={}",
        url::form_urlencoded::byte_serialize(qrcode_key.as_bytes()).collect::<String>()
    );
    let resp = state
        .bili_client
        .get(&api_url)
        .header("User-Agent", DEFAULT_USER_AGENT)
        .header("Referer", "https://www.bilibili.com/")
        .send()
        .await
        .map_err(|e| format!("轮询扫码状态失败：{}", e))?;

    let mut cookie_map: HashMap<String, String> = HashMap::new();
    for val in resp.headers().get_all("set-cookie").iter() {
        if let Ok(s) = val.to_str() {
            if let Some(kv) = s.split(';').next() {
                if let Some((k, v)) = kv.split_once('=') {
                    let key = k.trim();
                    let val_s = v.trim();
                    if !key.is_empty() && !val_s.is_empty() {
                        cookie_map.insert(key.to_string(), val_s.to_string());
                    }
                }
            }
        }
    }

    let json: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析扫码状态失败：{}", e))?;

    let data = json.get("data");
    let code = data
        .and_then(|d| d.get("code"))
        .and_then(|v| v.as_i64())
        .unwrap_or(-1);
    let message = data
        .and_then(|d| d.get("message"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    if code != 0 {
        let friendly = match code {
            86101 => "等待使用哔哩哔哩 App 扫码",
            86090 => "已扫码，请在手机上确认登录",
            86038 => "二维码已失效，请点击刷新",
            _ if !message.is_empty() => &message,
            _ => "等待扫码",
        };
        return Ok(BiliQrPollResult {
            code,
            message: friendly.to_string(),
            user: None,
        });
    }

    if let Some(nav_url) = data.and_then(|d| d.get("url")).and_then(|v| v.as_str()) {
        if let Ok(parsed) = Url::parse(nav_url) {
            for (k, v) in parsed.query_pairs() {
                if matches!(k.as_ref(), "DedeUserID" | "DedeUserID__ckMd5" | "SESSDATA" | "bili_jct")
                    && !v.is_empty()
                {
                    cookie_map
                        .entry(k.to_string())
                        .or_insert_with(|| v.to_string());
                }
            }
        }
    }

    if !cookie_map.contains_key("SESSDATA") {
        return Err("扫码已确认，但未提取到登录凭证，请重试".to_string());
    }

    let cookie_header = cookie_map
        .into_iter()
        .map(|(k, v)| format!("{}={}", k, v))
        .collect::<Vec<_>>()
        .join("; ");

    let user = persist_bili_cookie_and_refresh(&state, cookie_header).await?;
    Ok(BiliQrPollResult {
        code: 0,
        message: "登录成功".to_string(),
        user: Some(user),
    })
}

pub async fn save_manual_bili_cookie(
    state: &AppState,
    raw_cookie: String,
) -> Result<BiliUserInfo, String> {
    let trimmed = raw_cookie.trim().to_string();
    if trimmed.is_empty() {
        bili_logout(state).await?;
        return Ok(BiliUserInfo {
            logged_in: false,
            uname: String::new(),
            face: String::new(),
            mid: String::new(),
        });
    }

    let prev_cookie = state.settings.read().await.bilibili_cookie.clone();
    let user = persist_bili_cookie_and_refresh(state, trimmed).await?;
    if !user.logged_in {
        {
            let mut settings = state.settings.write().await;
            settings.bilibili_cookie = prev_cookie;
            let _ = storage::save_settings(&state.data_dir, &settings);
        }
        *state.bili_buvid.write().await = None;
        *state.wbi_key_cache.write().await = None;
        let _ = fetch_bili_user_info(state).await;
        return Err("该 Cookie 无效或已过期，请检查是否包含最新的 SESSDATA".to_string());
    }
    Ok(user)
}

async fn persist_bili_cookie_and_refresh(
    state: &AppState,
    cookie_header: String,
) -> Result<BiliUserInfo, String> {
    {
        let mut settings = state.settings.write().await;
        settings.bilibili_cookie = cookie_header;
        storage::save_settings(&state.data_dir, &settings)?;
    }
    *state.bili_buvid.write().await = None;
    *state.wbi_key_cache.write().await = None;

    let user = fetch_bili_user_info(state).await.unwrap_or(BiliUserInfo {
        logged_in: true,
        uname: "B站用户".to_string(),
        face: String::new(),
        mid: String::new(),
    });
    *state.bili_user.write().await = Some(user.clone());
    Ok(user)
}

pub fn open_bili_login_window(app: &AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(BILI_LOGIN_LABEL) {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
        return Ok(());
    }

    let url = Url::parse(BILI_LOGIN_URL).map_err(|e| e.to_string())?;
    WebviewWindowBuilder::new(app, BILI_LOGIN_LABEL, WebviewUrl::External(url))
        .title("登录 B站 - 登录成功后将自动保存并关闭此窗口")
        .inner_size(960.0, 720.0)
        .center()
        .resizable(true)
        .build()
        .map_err(|e| format!("打开 B站登录窗口失败：{}", e))?;

    // 后台轮询检测登录完成，自动同步 Cookie 并关闭登录窗口
    let app_handle = app.clone();
    tauri::async_runtime::spawn(async move {
        for _ in 0..180 {
            tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
            let Some(_win) = app_handle.get_webview_window(BILI_LOGIN_LABEL) else {
                break;
            };
            let state = app_handle.state::<Arc<AppState>>();
            if let Ok(user) = sync_bili_login_cookies(&app_handle, state.inner()).await {
                if user.logged_in {
                    let _ = app_handle.emit_to("main", "account-updated", "bilibili");
                    break;
                }
            }
        }
    });

    Ok(())
}

pub async fn sync_bili_login_cookies(
    app: &AppHandle,
    state: &AppState,
) -> Result<BiliUserInfo, String> {
    let win = app
        .get_webview_window(BILI_LOGIN_LABEL)
        .ok_or_else(|| "请先点击「手机号 / 密码登录」打开登录窗口".to_string())?;

    let mut cookie_map: HashMap<String, String> = HashMap::new();
    for raw in [
        "https://www.bilibili.com/",
        "https://passport.bilibili.com/",
        "https://api.bilibili.com/",
    ] {
        let Ok(url) = Url::parse(raw) else { continue };
        let Ok(cookies) = win.cookies_for_url(url) else {
            continue;
        };
        for c in cookies {
            let name = c.name().trim().to_string();
            let val = c.value().trim().to_string();
            if !name.is_empty() && !val.is_empty() {
                cookie_map.insert(name, val);
            }
        }
    }

    if !cookie_map.contains_key("SESSDATA") {
        return Err("尚未检测到 B站登录完成，请在弹窗中完成手机号或密码登录后再点击同步".to_string());
    }

    let cookie_header = cookie_map
        .into_iter()
        .map(|(k, v)| format!("{}={}", k, v))
        .collect::<Vec<_>>()
        .join("; ");

    let user = persist_bili_cookie_and_refresh(state, cookie_header).await?;
    let _ = win.close();
    Ok(user)
}

pub async fn import_bili_browser_cookies(
    state: &AppState,
    browser: &str,
) -> Result<BiliUserInfo, String> {
    let browser_clean = browser.trim().to_lowercase();
    if browser_clean.is_empty() {
        return Err("请选择浏览器".to_string());
    }
    let (bin, _) = ytdlp_config::resolve_executable(state, None).await?;
    let tmp_cookie = state.data_dir.join("tmp_bili_import_cookies.txt");
    let _ = fs::create_dir_all(&state.data_dir);

    let output = yt_dlp_command(&bin)
        .args([
            "--cookies-from-browser",
            &browser_clean,
            "--cookies",
            &tmp_cookie.to_string_lossy(),
            "--skip-download",
            "--no-warnings",
            "https://www.bilibili.com/",
        ])
        .output()
        .await
        .map_err(|e| format!("调用 yt-dlp 读取浏览器 Cookie 失败：{}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let lower = stderr.to_lowercase();
        let _ = fs::remove_file(&tmp_cookie);
        if lower.contains("dpapi")
            || lower.contains("10927")
            || lower.contains("app-bound")
            || lower.contains("failed to decrypt")
        {
            return Err("新版 Chrome / Edge 已启用 Windows 系统级 Cookie 加密（App-Bound），外部工具无法直接解密读取。请改用上方「扫码登录」或「手机号 / 密码登录」（或使用 Firefox 导入）。".to_string());
        }
        if lower.contains("could not copy") || lower.contains("database") {
            return Err(format!(
                "{} 浏览器正在运行并锁定了 Cookie 数据库。请先彻底关闭该浏览器再导入，或直接改用上方「手机号/密码登录」或「扫码登录」（无需关闭浏览器）。",
                browser_clean
            ));
        }
        return Err(format!(
            "读取 {} Cookie 失败：{}",
            browser_clean,
            stderr.lines().last().unwrap_or("未知错误")
        ));
    }

    let content = fs::read_to_string(&tmp_cookie).unwrap_or_default();
    let _ = fs::remove_file(&tmp_cookie);

    let mut pairs: HashMap<String, String> = HashMap::new();
    for line in content.lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() >= 7 && cols[0].contains("bilibili.com") {
            let k = cols[5].trim();
            let v = cols[6].trim();
            if !k.is_empty() && !v.is_empty() {
                pairs.insert(k.to_string(), v.to_string());
            }
        }
    }

    if !pairs.contains_key("SESSDATA") {
        return Err(format!(
            "在 {} 中未检测到已登录的 B站 Cookie，请确认已在浏览器登录 B站",
            browser_clean
        ));
    }

    let header = pairs
        .into_iter()
        .map(|(k, v)| format!("{}={}", k, v))
        .collect::<Vec<_>>()
        .join("; ");
    let user = persist_bili_cookie_and_refresh(state, header).await?;
    if !user.logged_in {
        return Err("提取到的 B站 Cookie 已过期，请重新登录".to_string());
    }
    Ok(user)
}

pub async fn fetch_bili_user_info(state: &AppState) -> Result<BiliUserInfo, String> {
    let cookie = state.settings.read().await.bilibili_cookie.trim().to_string();
    if cookie.is_empty() {
        let guest = BiliUserInfo {
            logged_in: false,
            uname: String::new(),
            face: String::new(),
            mid: String::new(),
        };
        *state.bili_user.write().await = Some(guest.clone());
        return Ok(guest);
    }

    let resp = state
        .bili_client
        .get("https://api.bilibili.com/x/web-interface/nav")
        .header("User-Agent", DEFAULT_USER_AGENT)
        .header("Referer", "https://www.bilibili.com/")
        .header("Cookie", cookie)
        .send()
        .await
        .map_err(|e| format!("检查 B站登录状态失败：{}", e))?;
    let json: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析 B站用户信息失败：{}", e))?;

    let data = json.get("data");
    let logged_in = data
        .and_then(|d| d.get("isLogin"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    let info = if logged_in {
        let d = data.unwrap();
        BiliUserInfo {
            logged_in: true,
            uname: d
                .get("uname")
                .and_then(|v| v.as_str())
                .unwrap_or("B站用户")
                .to_string(),
            face: d
                .get("face")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            mid: d
                .get("mid")
                .and_then(|v| v.as_i64())
                .map(|m| m.to_string())
                .unwrap_or_default(),
        }
    } else {
        BiliUserInfo {
            logged_in: false,
            uname: String::new(),
            face: String::new(),
            mid: String::new(),
        }
    };

    *state.bili_user.write().await = Some(info.clone());
    Ok(info)
}

pub async fn bili_logout(state: &AppState) -> Result<(), String> {
    {
        let mut settings = state.settings.write().await;
        settings.bilibili_cookie.clear();
        storage::save_settings(&state.data_dir, &settings)?;
    }
    *state.bili_buvid.write().await = None;
    *state.wbi_key_cache.write().await = None;
    *state.bili_user.write().await = Some(BiliUserInfo {
        logged_in: false,
        uname: String::new(),
        face: String::new(),
        mid: String::new(),
    });
    Ok(())
}

pub fn open_youtube_login_window(app: &AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(YT_LOGIN_LABEL) {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
        return Ok(());
    }

    let url = Url::parse(YT_LOGIN_URL).map_err(|e| e.to_string())?;
    WebviewWindowBuilder::new(app, YT_LOGIN_LABEL, WebviewUrl::External(url))
        .title("登录 YouTube - 登录完成跳转到首页后将自动保存并关闭")
        .inner_size(960.0, 720.0)
        .center()
        .resizable(true)
        .build()
        .map_err(|e| format!("打开 YouTube 登录窗口失败：{}", e))?;

    // 后台轮询检测登录跳转回 www.youtube.com，自动同步 Cookie 并关闭窗口
    let app_handle = app.clone();
    tauri::async_runtime::spawn(async move {
        for _ in 0..180 {
            tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
            let Some(win) = app_handle.get_webview_window(YT_LOGIN_LABEL) else {
                break;
            };
            let on_yt_home = win
                .url()
                .ok()
                .and_then(|u| u.host_str().map(|h| h.to_lowercase()))
                .map(|h| h.contains("youtube.com"))
                .unwrap_or(false);
            if !on_yt_home {
                continue;
            }
            let state = app_handle.state::<Arc<AppState>>();
            if let Ok(true) = sync_youtube_login_cookies(&app_handle, state.inner()).await {
                let _ = app_handle.emit_to("main", "account-updated", "youtube");
                break;
            }
        }
    });

    Ok(())
}

pub async fn sync_youtube_login_cookies(
    app: &AppHandle,
    state: &AppState,
) -> Result<bool, String> {
    let win = app
        .get_webview_window(YT_LOGIN_LABEL)
        .ok_or_else(|| "请先点击「打开 YouTube 登录窗口」并在弹窗中完成登录".to_string())?;

    let mut seen: HashMap<(String, String, String), String> = HashMap::new();
    let mut has_auth_marker = false;

    for raw_url in [
        "https://www.youtube.com/",
        "https://accounts.google.com/",
    ] {
        let Ok(url) = Url::parse(raw_url) else {
            continue;
        };
        let Ok(cookies) = win.cookies_for_url(url.clone()) else {
            continue;
        };
        for c in cookies {
            let name = c.name().to_string();
            let value = c.value().to_string();
            if matches!(
                name.as_str(),
                "SAPISID" | "__Secure-3PAPISID" | "SID" | "LOGIN_INFO"
            ) && !value.is_empty()
            {
                has_auth_marker = true;
            }

            let domain = c
                .domain()
                .map(|d| d.to_string())
                .unwrap_or_else(|| url.host_str().unwrap_or(".youtube.com").to_string());
            let include_sub = if domain.starts_with('.') {
                "TRUE"
            } else {
                "FALSE"
            };
            let path = c.path().unwrap_or("/").to_string();
            let secure = if c.secure().unwrap_or(false) {
                "TRUE"
            } else {
                "FALSE"
            };
            let expires = 1893456000i64;

            let line = format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}",
                domain, include_sub, path, secure, expires, name, value
            );
            seen.insert((domain, path, name), line);
        }
    }

    if !has_auth_marker {
        return Err(
            "尚未检测到登录完成，请在弹窗中完成 Google 登录并进入 YouTube 首页后再点击同步"
                .to_string(),
        );
    }

    let cookie_path = storage::youtube_cookies_file(&state.data_dir);
    if let Some(parent) = cookie_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{}", e))?;
    }

    let mut content = String::from("# Netscape HTTP Cookie File\n# Generated by SoundSail\n");
    for line in seen.into_values() {
        content.push_str(&line);
        content.push('\n');
    }
    fs::write(&cookie_path, content)
        .map_err(|e| format!("保存 YouTube 登录态失败：{}", e))?;

    state.audio_cache.write().await.clear();
    let _ = win.close();
    Ok(true)
}

pub async fn youtube_logout(state: &AppState) -> Result<(), String> {
    let cookie_path = storage::youtube_cookies_file(&state.data_dir);
    if cookie_path.exists() {
        let _ = fs::remove_file(&cookie_path);
    }
    yt_innertube::clear_oauth_tokens(state);
    {
        let mut settings = state.settings.write().await;
        settings.youtube_browser_cookies.clear();
        storage::save_settings(&state.data_dir, &settings)?;
    }
    state.audio_cache.write().await.clear();
    Ok(())
}

pub async fn get_account_status(state: &AppState) -> AccountStatus {
    let cached_bili = state.bili_user.read().await.clone();
    let bili = match cached_bili {
        Some(u) => u,
        None => fetch_bili_user_info(state).await.unwrap_or(BiliUserInfo {
            logged_in: false,
            uname: String::new(),
            face: String::new(),
            mid: String::new(),
        }),
    };

    let cookie_path = storage::youtube_cookies_file(&state.data_dir);
    let youtube_has_cookies = fs::metadata(&cookie_path)
        .map(|m| m.is_file() && m.len() > 0)
        .unwrap_or(false);
    let youtube_oauth_signed_in = yt_innertube::has_oauth_tokens(state);
    let youtube_browser = state.settings.read().await.youtube_browser_cookies.clone();

    AccountStatus {
        bili,
        youtube_has_cookies,
        youtube_oauth_signed_in,
        youtube_browser,
    }
}
