use std::str::FromStr;

use tauri::{AppHandle, Emitter};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::models::AppSettings;
use crate::tray;

pub fn apply_global_shortcuts(app: &AppHandle, settings: &AppSettings) {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();

    if !settings.global_shortcuts_enabled {
        return;
    }

    let bindings = [
        (settings.shortcut_play_pause.trim(), "toggle-play"),
        (settings.shortcut_prev.trim(), "prev"),
        (settings.shortcut_next.trim(), "next"),
        (settings.shortcut_lyric.trim(), "toggle-lyric"),
    ];

    for (combo, action) in bindings {
        if combo.is_empty() {
            continue;
        }
        let Ok(shortcut) = Shortcut::from_str(combo) else {
            continue;
        };
        let action_owned = action.to_string();
        let _ = gs.on_shortcut(shortcut, move |app_handle, _sc, event| {
            if event.state != ShortcutState::Pressed {
                return;
            }
            if action_owned == "toggle-lyric" {
                let _ = tray::toggle_lyric_window_inner(app_handle);
            } else {
                let _ = app_handle.emit_to("main", "tray-action", action_owned.as_str());
            }
        });
    }
}
