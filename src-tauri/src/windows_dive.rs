use std::{
    sync::atomic::{AtomicU64, Ordering},
    sync::Arc,
    time::Duration,
};

use tauri::{AppHandle, Emitter, Manager, WebviewWindow, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{
        Input::KeyboardAndMouse::IsWindowEnabled,
        WindowsAndMessaging::{GetClassNameW, GetForegroundWindow, GetWindowThreadProcessId, IsWindow},
    },
};

const LABEL: &str = "main";

#[derive(PartialEq, Eq)]
enum Foreground {
    Sate,
    Switching,
    OtherApp,
}

fn foreground(main: HWND) -> Foreground {
    unsafe {
        let active = GetForegroundWindow();
        if active.is_null() {
            return Foreground::Switching;
        }
        let mut owner = 0;
        GetWindowThreadProcessId(active, &mut owner);
        // Native pickers and confirmation dialogs can take focus from the editor.
        if owner == std::process::id() || IsWindowEnabled(main) == 0 {
            return Foreground::Sate;
        }
        let mut class = [0; 64];
        let len = GetClassNameW(active, class.as_mut_ptr(), class.len() as i32);
        let class = String::from_utf16_lossy(&class[..len as usize]);
        match class.as_str() {
            "MultitaskingViewFrame" | "TaskSwitcherWnd" => Foreground::Switching,
            _ => Foreground::OtherApp,
        }
    }
}

pub fn setup(app: &AppHandle, show_at_launch: bool) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window(LABEL) else {
        return Ok(());
    };
    let main = window.hwnd()?.0 as usize;
    let focus_generation = Arc::new(AtomicU64::new(0));
    let watched = window.clone();
    window.on_window_event(move |event| {
        let WindowEvent::Focused(focused) = event else {
            return;
        };
        let generation = focus_generation.fetch_add(1, Ordering::Relaxed) + 1;
        if *focused {
            let _ = watched.set_always_on_top(true);
            return;
        }
        let watched = watched.clone();
        let focus_generation = focus_generation.clone();
        std::thread::spawn(move || {
            // Alt+Tab can briefly take focus before the user has chosen a window.
            loop {
                std::thread::sleep(Duration::from_millis(150));
                let hwnd = main as HWND;
                if focus_generation.load(Ordering::Relaxed) != generation || unsafe { IsWindow(hwnd) } == 0 {
                    return;
                }
                match foreground(hwnd) {
                    Foreground::Switching => continue,
                    Foreground::Sate => return,
                    Foreground::OtherApp => break,
                }
            }
            let overlay = watched.clone();
            let _ = watched.run_on_main_thread(move || {
                if focus_generation.load(Ordering::Relaxed) != generation
                    || foreground(main as HWND) != Foreground::OtherApp
                {
                    return;
                }
                // A failed save should leave the document open behind the new foreground app.
                let _ = overlay.set_always_on_top(false);
                let _ = overlay.emit_to(LABEL, "dive-hide-requested", true);
            });
        });
    });
    if show_at_launch {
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
    window.set_always_on_top(true)?;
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
pub fn hide_dive(window: WebviewWindow, focus_lost: bool) -> Result<bool, String> {
    let hide = || -> tauri::Result<bool> {
        if focus_lost && foreground(window.hwnd()?.0 as HWND) != Foreground::OtherApp {
            return Ok(false);
        }
        window.set_always_on_top(false)?;
        window.minimize()?;
        Ok(true)
    };
    hide().map_err(|error| error.to_string())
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
                        let _ = app.emit_to(LABEL, "dive-hide-requested", false);
                    } else {
                        show(app);
                    }
                }
            })
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}
