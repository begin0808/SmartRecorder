mod audio;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::UNIX_EPOCH;

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, Size, State, WebviewWindow, WindowEvent};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

use crate::audio::apps::{list_audio_apps, AudioAppInfo};
use crate::audio::wasapi::{list_mic_devices, MicDeviceInfo};
use crate::audio::{AudioEngine, EngineStatusSnapshot, RecordingConfig, SavedSegmentEvent};

pub struct AppPrefsState {
    pub close_to_tray: AtomicBool,
    pub hotkeys_enabled: AtomicBool,
    pub output_dir: Mutex<String>,
}

impl AppPrefsState {
    fn new(default_dir: String) -> Self {
        Self {
            close_to_tray: AtomicBool::new(true),
            hotkeys_enabled: AtomicBool::new(true),
            output_dir: Mutex::new(default_dir),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingFileItem {
    pub path: String,
    pub file_name: String,
    pub size_bytes: u64,
    pub modified_ms: u64,
    pub extension: String,
}

fn default_output_dir_path() -> String {
    let base = dirs::audio_dir()
        .or_else(dirs::document_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("Sonara");
    let _ = std::fs::create_dir_all(&dir);
    dir.to_string_lossy().into_owned()
}

fn shortcut_defs() -> [(Shortcut, &'static str); 4] {
    let mods = Modifiers::CONTROL | Modifiers::SHIFT;
    [
        (Shortcut::new(Some(mods), Code::KeyR), "toggle_record"),
        (Shortcut::new(Some(mods), Code::KeyP), "toggle_pause"),
        (Shortcut::new(Some(mods), Code::KeyS), "manual_split"),
        (Shortcut::new(Some(mods), Code::KeyM), "toggle_mic_mute"),
    ]
}

fn register_all_hotkeys(app: &AppHandle) -> Vec<String> {
    let mut failed = Vec::new();
    for (sc, label) in shortcut_defs() {
        if let Err(e) = app.global_shortcut().register(sc) {
            failed.push(format!("{label}: {e}"));
        }
    }
    failed
}

fn unregister_all_hotkeys(app: &AppHandle) {
    let _ = app.global_shortcut().unregister_all();
}

fn show_and_focus_main(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

#[tauri::command]
fn cmd_list_audio_apps() -> Result<Vec<AudioAppInfo>, String> {
    list_audio_apps()
}

#[tauri::command]
fn cmd_list_mic_devices() -> Result<Vec<MicDeviceInfo>, String> {
    list_mic_devices()
}

#[tauri::command]
fn cmd_set_mic_live(engine: State<'_, AudioEngine>, muted: bool, gain: f32) {
    engine.set_mic_live(muted, gain);
}

#[tauri::command]
fn cmd_set_app_prefs(
    app: AppHandle,
    prefs: State<'_, AppPrefsState>,
    close_to_tray: bool,
    hotkeys_enabled: bool,
    output_dir: Option<String>,
) -> Result<Vec<String>, String> {
    prefs.close_to_tray.store(close_to_tray, Ordering::Relaxed);
    if let Some(dir) = output_dir.filter(|d| !d.trim().is_empty()) {
        *prefs.output_dir.lock() = dir;
    }

    let prev_hk = prefs.hotkeys_enabled.swap(hotkeys_enabled, Ordering::Relaxed);
    if hotkeys_enabled && !prev_hk {
        Ok(register_all_hotkeys(&app))
    } else if !hotkeys_enabled && prev_hk {
        unregister_all_hotkeys(&app);
        Ok(Vec::new())
    } else {
        Ok(Vec::new())
    }
}

#[tauri::command]
fn cmd_hide_to_tray(window: WebviewWindow) -> Result<(), String> {
    window.hide().map_err(|e| format!("{e}"))
}

#[tauri::command]
fn cmd_quit_app(app: AppHandle, engine: State<'_, AudioEngine>) {
    let _ = engine.stop(&app);
    unregister_all_hotkeys(&app);
    app.exit(0);
}

#[tauri::command]
fn cmd_get_default_output_dir() -> String {
    default_output_dir_path()
}

#[tauri::command]
fn cmd_start_recording(
    app: AppHandle,
    engine: State<'_, AudioEngine>,
    prefs: State<'_, AppPrefsState>,
    config: RecordingConfig,
) -> Result<EngineStatusSnapshot, String> {
    if !config.output_dir.trim().is_empty() {
        *prefs.output_dir.lock() = config.output_dir.clone();
    }
    engine.start(app, config)
}

#[tauri::command]
fn cmd_pause_recording(engine: State<'_, AudioEngine>) -> Result<(), String> {
    engine.pause()
}

#[tauri::command]
fn cmd_resume_recording(engine: State<'_, AudioEngine>) -> Result<(), String> {
    engine.resume()
}

#[tauri::command]
fn cmd_split_segment(engine: State<'_, AudioEngine>) -> Result<(), String> {
    engine.request_manual_split()
}

#[tauri::command]
fn cmd_stop_recording(
    app: AppHandle,
    engine: State<'_, AudioEngine>,
) -> Result<Option<SavedSegmentEvent>, String> {
    engine.stop(&app)
}

#[tauri::command]
fn cmd_get_engine_status(engine: State<'_, AudioEngine>) -> EngineStatusSnapshot {
    engine.get_status()
}

#[tauri::command]
fn cmd_list_recordings(output_dir: String) -> Result<Vec<RecordingFileItem>, String> {
    let dir = Path::new(&output_dir);
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut items = Vec::new();
    let entries = std::fs::read_dir(dir).map_err(|e| format!("讀取資料夾失敗: {e}"))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        if !matches!(ext.as_str(), "mp3" | "wav" | "m4a") {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let modified_ms = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();

        items.push(RecordingFileItem {
            path: path.to_string_lossy().into_owned(),
            file_name,
            size_bytes: meta.len(),
            modified_ms,
            extension: ext,
        });
    }
    items.sort_by(|a, b| b.modified_ms.cmp(&a.modified_ms));
    Ok(items)
}

#[tauri::command]
fn cmd_rename_recording(old_path: String, new_stem: String) -> Result<RecordingFileItem, String> {
    let old = PathBuf::from(&old_path);
    if !old.exists() {
        return Err("找不到原始檔案".to_string());
    }
    let clean: String = new_stem
        .trim()
        .chars()
        .map(|c| {
            if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    if clean.is_empty() {
        return Err("檔名不能為空".to_string());
    }
    let ext = old
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("mp3")
        .to_string();
    let new_file_name = if clean.to_lowercase().ends_with(&format!(".{}", ext.to_lowercase())) {
        clean
    } else {
        format!("{clean}.{ext}")
    };
    let parent = old.parent().ok_or_else(|| "無效路徑".to_string())?;
    let new_path = parent.join(&new_file_name);
    if new_path == old {
        let meta = std::fs::metadata(&old).map_err(|e| format!("{e}"))?;
        let modified_ms = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        return Ok(RecordingFileItem {
            path: old_path,
            file_name: new_file_name,
            size_bytes: meta.len(),
            modified_ms,
            extension: ext.to_lowercase(),
        });
    }
    if new_path.exists() {
        return Err("已有相同檔名存在".to_string());
    }
    std::fs::rename(&old, &new_path).map_err(|e| format!("重新命名失敗: {e}"))?;
    let meta = std::fs::metadata(&new_path).map_err(|e| format!("{e}"))?;
    let modified_ms = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    Ok(RecordingFileItem {
        path: new_path.to_string_lossy().into_owned(),
        file_name: new_file_name,
        size_bytes: meta.len(),
        modified_ms,
        extension: ext.to_lowercase(),
    })
}

#[tauri::command]
fn cmd_delete_recording(path: String) -> Result<(), String> {
    let p = Path::new(&path);
    if p.exists() {
        std::fs::remove_file(p).map_err(|e| format!("刪除檔案失敗: {e}"))?;
    }
    Ok(())
}

#[tauri::command]
fn cmd_reveal_in_explorer(path: String) -> Result<(), String> {
    Command::new("explorer")
        .args(["/select,", &path])
        .spawn()
        .map_err(|e| format!("開啟檔案總管失敗: {e}"))?;
    Ok(())
}

#[tauri::command]
fn cmd_open_folder(dir: String) -> Result<(), String> {
    let _ = std::fs::create_dir_all(&dir);
    Command::new("explorer")
        .arg(&dir)
        .spawn()
        .map_err(|e| format!("開啟資料夾失敗: {e}"))?;
    Ok(())
}

#[tauri::command]
fn cmd_set_window_mode(
    window: WebviewWindow,
    mini: bool,
    always_on_top: bool,
) -> Result<(), String> {
    if mini {
        let _ = window.set_min_size(Some(Size::Logical(LogicalSize::new(340.0, 64.0))));
        window
            .set_size(Size::Logical(LogicalSize::new(390.0, 68.0)))
            .map_err(|e| format!("{e}"))?;
        let _ = window.set_resizable(false);
        let _ = window.set_always_on_top(true);
    } else {
        let _ = window.set_resizable(true);
        let _ = window.set_min_size(Some(Size::Logical(LogicalSize::new(740.0, 490.0))));
        window
            .set_size(Size::Logical(LogicalSize::new(840.0, 540.0)))
            .map_err(|e| format!("{e}"))?;
        let _ = window.set_always_on_top(always_on_top);
    }
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let default_dir = default_output_dir_path();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    for (sc, action) in shortcut_defs() {
                        if shortcut == &sc {
                            let _ = app.emit("hotkey-action", action);
                            break;
                        }
                    }
                })
                .build(),
        )
        .manage(AudioEngine::new())
        .manage(AppPrefsState::new(default_dir))
        .setup(|app| {
            // Register default global shortcuts cleanly
            let _ = register_all_hotkeys(app.handle());

            // Build Windows System Tray Menu
            let i_show =
                MenuItem::with_id(app, "show", "顯示 Studio0808 智慧錄音機", true, None::<&str>)?;
            let i_rec = MenuItem::with_id(
                app,
                "toggle_record",
                "開始／停止錄音  (Ctrl+Shift+R)",
                true,
                None::<&str>,
            )?;
            let i_pause = MenuItem::with_id(
                app,
                "toggle_pause",
                "暫停／繼續  (Ctrl+Shift+P)",
                true,
                None::<&str>,
            )?;
            let i_split = MenuItem::with_id(
                app,
                "manual_split",
                "立即切段存檔  (Ctrl+Shift+S)",
                true,
                None::<&str>,
            )?;
            let i_mini = MenuItem::with_id(app, "toggle_mini", "切換迷你懸浮條", true, None::<&str>)?;
            let i_folder = MenuItem::with_id(app, "open_folder", "開啟錄音資料夾", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let i_quit = MenuItem::with_id(app, "quit", "結束程式", true, None::<&str>)?;

            let menu = Menu::with_items(
                app,
                &[&i_show, &i_rec, &i_pause, &i_split, &i_mini, &i_folder, &sep, &i_quit],
            )?;

            let mut tray_builder = TrayIconBuilder::with_id("sonara-tray")
                .menu(&menu)
                .tooltip("Studio0808 智慧錄音機 v1.0.0")
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => show_and_focus_main(app),
                    "toggle_record" => {
                        let _ = app.emit("hotkey-action", "toggle_record");
                    }
                    "toggle_pause" => {
                        let _ = app.emit("hotkey-action", "toggle_pause");
                    }
                    "manual_split" => {
                        let _ = app.emit("hotkey-action", "manual_split");
                    }
                    "toggle_mini" => {
                        show_and_focus_main(app);
                        let _ = app.emit("hotkey-action", "toggle_mini");
                    }
                    "open_folder" => {
                        let dir = app.state::<AppPrefsState>().output_dir.lock().clone();
                        let _ = std::fs::create_dir_all(&dir);
                        let _ = Command::new("explorer").arg(&dir).spawn();
                    }
                    "quit" => {
                        let engine = app.state::<AudioEngine>();
                        let _ = engine.stop(app);
                        unregister_all_hotkeys(app);
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_and_focus_main(tray.app_handle());
                    }
                });

            if let Some(icon) = app.default_window_icon().cloned() {
                tray_builder = tray_builder.icon(icon);
            }
            tray_builder.build(app)?;

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                let close_to_tray = app
                    .state::<AppPrefsState>()
                    .close_to_tray
                    .load(Ordering::Relaxed);
                if close_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                } else {
                    let engine = app.state::<AudioEngine>();
                    let _ = engine.stop(app);
                    unregister_all_hotkeys(app);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            cmd_list_audio_apps,
            cmd_list_mic_devices,
            cmd_set_mic_live,
            cmd_set_app_prefs,
            cmd_hide_to_tray,
            cmd_quit_app,
            cmd_get_default_output_dir,
            cmd_start_recording,
            cmd_pause_recording,
            cmd_resume_recording,
            cmd_split_segment,
            cmd_stop_recording,
            cmd_get_engine_status,
            cmd_list_recordings,
            cmd_rename_recording,
            cmd_delete_recording,
            cmd_reveal_in_explorer,
            cmd_open_folder,
            cmd_set_window_mode,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Studio0808 Sonara");
}
