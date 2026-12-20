mod platform;

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
use tauri::Manager;
use tauri_plugin_opener::OpenerExt;

#[cfg(target_os = "macos")]
mod dive;
#[cfg(target_os = "windows")]
#[path = "windows_dive.rs"]
mod dive;

#[tauri::command]
fn reveal_in_file_manager(app: tauri::AppHandle, path: String) -> Result<(), String> {
    app.opener()
        .reveal_item_in_dir(path)
        .map_err(|e| format!("ファイルを表示できませんでした: {e}"))
}

#[tauri::command]
async fn run_publish_command(
    command: String,
    slug: String,
    title: String,
    content: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        platform::run_publish_command(&command, &slug, &title, &content)
    })
    .await
    .map_err(|e| format!("コマンド実行スレッドの異常終了: {e}"))?
}

/// ログイン時に起動したときに付ける引数（環境設定の「ログイン時に起動する」。tauri-plugin-autostart が登録する）
const LAUNCHED_AT_LOGIN_ARG: &str = "--launched-at-login";

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(target_os = "windows")]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| {
        dive::show(app);
    }));
    let builder = builder
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![LAUNCHED_AT_LOGIN_ARG]),
        ))
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_persisted_scope::init())
        .plugin(
            tauri_plugin_opener::Builder::new()
                .open_js_links_on_click(false)
                .build(),
        )
        .plugin(tauri_plugin_sql::Builder::default().build());
    #[cfg(target_os = "macos")]
    let builder = builder.plugin(tauri_nspanel::init());
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    let builder = builder.plugin(tauri_plugin_global_shortcut::Builder::new().build());
    builder
        .invoke_handler(tauri::generate_handler![
            run_publish_command,
            reveal_in_file_manager,
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            dive::hide_dive,
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            dive::set_hotkey,
            #[cfg(target_os = "macos")]
            dive::dive_attach,
            #[cfg(target_os = "macos")]
            dive::dive_ready,
            #[cfg(target_os = "macos")]
            dive::dive_exit_done,
            #[cfg(target_os = "macos")]
            dive::set_dive_blur
        ])
        .setup(|app| {
            // Sate の画面は隠れた状態で作られる。macOS では Dive として、起動・ホットキー・Dock・Cmd+Tab で出す（dive.rs）。
            // ログイン時に起動したときは出さずに待つ
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            dive::setup(app.handle(), !std::env::args().any(|arg| arg == LAUNCHED_AT_LOGIN_ARG))?;
            #[cfg(not(any(target_os = "macos", target_os = "windows")))]
            if let Some(window) = app.get_webview_window("main") {
                window.show()?;
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event {
                // Dock のクリック（Sate がすでに前面のときも来る）
                dive::show(app);
            }
            #[cfg(not(target_os = "macos"))]
            let _ = (app, event);
        });
}
