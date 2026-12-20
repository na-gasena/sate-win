use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

const LABEL: &str = "main";

pub fn setup(app: &AppHandle, show_at_launch: bool) -> tauri::Result<()> {
    if show_at_launch {
        let Some(window) = app.get_webview_window(LABEL) else {
            return Ok(());
        };
        show_window(&window)?;
    }
    Ok(())
}

fn show_window(window: &WebviewWindow) -> tauri::Result<()> {
    if window.is_minimized()? {
        window.unminimize()?;
    }
    let cursor = window.cursor_position()?;
    if let Some(monitor) = window.monitor_from_point(cursor.x, cursor.y)? {
        if window.current_monitor()?.as_ref().map(|current| current.position())
            != Some(monitor.position())
        {
            window.set_fullscreen(false)?;
            window.set_position(*monitor.position())?;
        }
    }
    window.set_fullscreen(true)?;
    window.show()?;
    window.set_focus()
}

pub fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL) {
        if let Err(error) = show_window(&window) {
            eprintln!("Sate の画面を表示できませんでした: {error}");
        }
    }
}

#[tauri::command]
pub fn hide_dive(window: WebviewWindow) -> Result<(), String> {
    window.minimize().map_err(|error| error.to_string())
}

#[tauri::command]
pub fn set_hotkey(app: AppHandle, hotkey: Option<String>) -> Result<(), String> {
    let hotkey = hotkey
        .map(|value| value.parse::<Shortcut>())
        .transpose()
        .map_err(|error| error.to_string())?;
    let manager = app.global_shortcut();
    manager.unregister_all().map_err(|error| error.to_string())?;
    if let Some(hotkey) = hotkey {
        manager
            .on_shortcut(hotkey, |app, _, event| {
                if event.state != ShortcutState::Pressed {
                    return;
                }
                if let Some(window) = app.get_webview_window(LABEL) {
                    if window.is_focused().unwrap_or(false) {
                        let _ = app.emit_to(LABEL, "dive-hide-requested", ());
                    } else {
                        show(app);
                    }
                }
            })
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}
