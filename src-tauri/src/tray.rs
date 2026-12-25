use std::sync::atomic::Ordering;
use std::sync::Arc;

use tauri::{
    image::Image,
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager,
};

use crate::models::{AppState, LyricState, TrayControls};

pub fn setup_tray(app: &AppHandle, state: &Arc<AppState>) -> Result<(), String> {
    let now_playing = MenuItem::with_id(
        app,
        "now_playing",
        "♪ SoundSail · 暂未播放",
        false,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;
    let sep0 = PredefinedMenuItem::separator(app).map_err(|e| e.to_string())?;

    let toggle_play = MenuItem::with_id(app, "toggle_play", "播放 / 暂停", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let prev = MenuItem::with_id(app, "prev", "上一首", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let next = MenuItem::with_id(app, "next", "下一首", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let mute = CheckMenuItem::with_id(app, "toggle_mute", "静音", true, false, None::<&str>)
        .map_err(|e| e.to_string())?;

    let current_mode = app
        .state::<Arc<AppState>>()
        .settings
        .try_read()
        .map(|s| s.play_mode.clone())
        .unwrap_or_else(|_| "order".to_string());
    let mode_order = CheckMenuItem::with_id(
        app,
        "mode_order",
        "顺序播放",
        true,
        current_mode == "order",
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;
    let mode_loop = CheckMenuItem::with_id(
        app,
        "mode_loop",
        "单曲循环",
        true,
        current_mode == "loop",
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;
    let mode_shuffle = CheckMenuItem::with_id(
        app,
        "mode_shuffle",
        "随机播放",
        true,
        current_mode == "shuffle",
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;
    let mode_sub = Submenu::with_items(
        app,
        "播放模式",
        true,
        &[&mode_order, &mode_loop, &mode_shuffle],
    )
    .map_err(|e| e.to_string())?;

    let sep1 = PredefinedMenuItem::separator(app).map_err(|e| e.to_string())?;
    let toggle_lyric =
        MenuItem::with_id(app, "toggle_lyric", "显示 / 隐藏桌面歌词", true, None::<&str>)
            .map_err(|e| e.to_string())?;
    let lock_lyric = CheckMenuItem::with_id(
        app,
        "lock_lyric",
        "锁定歌词（鼠标穿透）",
        true,
        false,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;

    let sep2 = PredefinedMenuItem::separator(app).map_err(|e| e.to_string())?;
    let show_main = MenuItem::with_id(app, "show_main", "打开主窗口", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let open_lyrics = MenuItem::with_id(app, "open_lyrics", "打开歌词面板", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let sep3 = PredefinedMenuItem::separator(app).map_err(|e| e.to_string())?;
    let quit = MenuItem::with_id(app, "quit", "退出 SoundSail", true, None::<&str>)
        .map_err(|e| e.to_string())?;

    if let Ok(mut slot) = state.tray_lock_item.lock() {
        *slot = Some(lock_lyric.clone());
    }
    if let Ok(mut ctrl) = state.tray_controls.lock() {
        *ctrl = Some(TrayControls {
            now_playing: now_playing.clone(),
            toggle_play: toggle_play.clone(),
            mute: mute.clone(),
            mode_order: mode_order.clone(),
            mode_loop: mode_loop.clone(),
            mode_shuffle: mode_shuffle.clone(),
        });
    }

    let menu = Menu::with_items(
        app,
        &[
            &now_playing,
            &sep0,
            &toggle_play,
            &prev,
            &next,
            &mute,
            &mode_sub,
            &sep1,
            &toggle_lyric,
            &lock_lyric,
            &sep2,
            &show_main,
            &open_lyrics,
            &sep3,
            &quit,
        ],
    )
    .map_err(|e| e.to_string())?;

    let icon = Image::from_bytes(include_bytes!("../icons/32x32.png"))
        .map_err(|e| format!("加载托盘图标失败: {}", e))?;

    TrayIconBuilder::with_id("main-tray")
        .icon(icon)
        .tooltip("SoundSail - 纯音频播放器")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_main_window(tray.app_handle());
            }
        })
        .on_menu_event(|app, event| match event.id.as_ref() {
            "toggle_play" => {
                let _ = app.emit_to("main", "tray-action", "toggle-play");
            }
            "prev" => {
                let _ = app.emit_to("main", "tray-action", "prev");
            }
            "next" => {
                let _ = app.emit_to("main", "tray-action", "next");
            }
            "toggle_mute" => {
                let _ = app.emit_to("main", "tray-action", "toggle-mute");
            }
            "mode_order" => {
                let _ = app.emit_to("main", "tray-action", "mode-order");
            }
            "mode_loop" => {
                let _ = app.emit_to("main", "tray-action", "mode-loop");
            }
            "mode_shuffle" => {
                let _ = app.emit_to("main", "tray-action", "mode-shuffle");
            }
            "toggle_lyric" => {
                let _ = toggle_lyric_window_inner(app);
            }
            "lock_lyric" => {
                let state = app.state::<Arc<AppState>>();
                let next_locked = !state.lyric_locked.load(Ordering::Relaxed);
                let _ = set_lyric_locked_inner(app, &state, next_locked);
            }
            "show_main" => {
                show_main_window(app);
            }
            "open_lyrics" => {
                show_main_window(app);
                let _ = app.emit_to("main", "tray-action", "open-lyrics");
            }
            "quit" => {
                app.exit(0);
            }
            _ => {}
        })
        .build(app)
        .map_err(|e| format!("创建系统托盘失败: {}", e))?;

    Ok(())
}

fn truncate_display_width(text: &str, max_width: usize) -> String {
    let mut width = 0usize;
    let mut out = String::new();
    let mut truncated = false;
    for ch in text.chars() {
        let w = if ch.is_ascii() { 1 } else { 2 };
        if width + w > max_width {
            truncated = true;
            break;
        }
        width += w;
        out.push(ch);
    }
    if truncated {
        format!("{}…", out)
    } else {
        out
    }
}

pub fn update_tray_status_inner(
    app: &AppHandle,
    state: &AppState,
    title: &str,
    artist: &str,
    playing: bool,
    muted: bool,
    play_mode: &str,
) {
    let icon_prefix = if playing { "▶ " } else { "❚❚ " };
    let menu_label = if title.trim().is_empty() {
        "♪ 暂未播放".to_string()
    } else {
        format!("{}{}", icon_prefix, truncate_display_width(title.trim(), 18))
    };

    if let Some(tray) = app.tray_by_id("main-tray") {
        let tip = if title.trim().is_empty() {
            "SoundSail - 纯音频播放器".to_string()
        } else if artist.trim().is_empty() {
            format!("SoundSail · {}{}", icon_prefix, title.trim())
        } else {
            format!("SoundSail · {}{} - {}", icon_prefix, title.trim(), artist.trim())
        };
        let _ = tray.set_tooltip(Some(&tip));
    }

    if let Ok(guard) = state.tray_controls.lock() {
        if let Some(ctrl) = guard.as_ref() {
            let _ = ctrl.now_playing.set_text(&menu_label);
            let _ = ctrl
                .toggle_play
                .set_text(if playing { "暂停播放" } else { "继续播放" });
            let _ = ctrl.mute.set_checked(muted);
            let _ = ctrl.mode_order.set_checked(play_mode == "order");
            let _ = ctrl.mode_loop.set_checked(play_mode == "loop");
            let _ = ctrl.mode_shuffle.set_checked(play_mode == "shuffle");
        }
    }
}

pub fn show_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

pub fn toggle_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let visible = win.is_visible().unwrap_or(false);
        let minimized = win.is_minimized().unwrap_or(false);
        if visible && !minimized {
            let _ = win.hide();
        } else {
            let _ = win.show();
            let _ = win.unminimize();
            let _ = win.set_focus();
        }
    }
}

pub fn toggle_lyric_window_inner(app: &AppHandle) -> Result<bool, String> {
    let win = app
        .get_webview_window("lyric")
        .ok_or_else(|| "未找到歌词窗口".to_string())?;
    let visible = win.is_visible().unwrap_or(false);
    let next_visible = !visible;
    if next_visible {
        win.show().map_err(|e| e.to_string())?;
    } else {
        win.hide().map_err(|e| e.to_string())?;
    }
    let _ = app.emit_to("main", "lyric-visible-changed", next_visible);
    Ok(next_visible)
}

pub fn set_lyric_locked_inner(
    app: &AppHandle,
    state: &AppState,
    locked: bool,
) -> Result<bool, String> {
    state.lyric_locked.store(locked, Ordering::Relaxed);
    if let Some(win) = app.get_webview_window("lyric") {
        win.set_ignore_cursor_events(locked)
            .map_err(|e| format!("切换鼠标穿透失败: {}", e))?;
    }
    if let Ok(slot) = state.tray_lock_item.lock() {
        if let Some(item) = slot.as_ref() {
            let _ = item.set_checked(locked);
        }
    }
    let _ = app.emit("lyric-lock-changed", locked);
    Ok(locked)
}

pub fn get_lyric_state_inner(app: &AppHandle, state: &AppState) -> LyricState {
    let visible = app
        .get_webview_window("lyric")
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false);
    let locked = state.lyric_locked.load(Ordering::Relaxed);
    LyricState { visible, locked }
}
