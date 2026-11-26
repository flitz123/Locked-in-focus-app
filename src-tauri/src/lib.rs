pub mod focus_manager;
pub mod matcher;
pub mod models;
pub mod platform;
pub mod scanner;
pub mod website_bridge;

use focus_manager::{FocusManager, UiBridge};
use models::{
    ActionResult, AppFileResult, AppInfo, AppLists, ApprovalRequestPayload, ApprovalResult,
    DesktopNotificationPayload, FocusSettings, FocusUpdatePayload, ManualAppResult, ScanResult,
    SessionStartSettings, SessionStatus, SessionSummary, SessionUpdatePayload, SettingsResult,
    StartSessionResult, StopSessionResult, WebsiteBridgeStatus,
};
use platform::{PlatformBackend, SystemPlatform};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;
use tokio::sync::Mutex;

struct TauriUiBridge {
    app_handle: AppHandle,
}

impl UiBridge for TauriUiBridge {
    fn emit_session_update(&self, payload: SessionUpdatePayload) {
        let _ = self.app_handle.emit("session-update", payload);
    }

    fn emit_focus_update(&self, payload: FocusUpdatePayload) {
        let _ = self.app_handle.emit("focus-update", payload);
    }

    fn emit_session_summary(&self, payload: SessionSummary) {
        let _ = self.app_handle.emit("session-summary", payload);
    }

    fn emit_approval_request(&self, payload: ApprovalRequestPayload) {
        let _ = self.app_handle.emit("app-approval-request", payload);
    }

    fn emit_desktop_notification(&self, payload: DesktopNotificationPayload, show_native: bool) {
        if show_native {
            let title = if payload.title.is_empty() {
                "Locked-In Focus Session".to_string()
            } else {
                payload.title.clone()
            };
            let _ = self
                .app_handle
                .notification()
                .builder()
                .title(&title)
                .body(&payload.body)
                .show();
        }
        let _ = self.app_handle.emit("desktop-notification", payload);
    }

    fn minimize_window(&self) {
        if let Some(window) = self.app_handle.get_webview_window("main") {
            if !window.is_minimized().unwrap_or(false) {
                let _ = window.minimize();
            }
        }
    }

    fn restore_and_focus_window(&self) {
        if let Some(window) = self.app_handle.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
        }
    }
}

pub struct AppState {
    pub focus_manager: Arc<Mutex<FocusManager>>,
    pub website_bridge_available: bool,
}

fn spawn_monitoring_loop(
    manager: Arc<Mutex<FocusManager>>,
    interval_ms: u64,
    expected_generation: u64,
) {
    tauri::async_runtime::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_millis(interval_ms));
        // Consume the immediate first tick so monitoring starts after `interval_ms`
        ticker.tick().await;
        loop {
            ticker.tick().await;
            let mut guard = manager.lock().await;
            if !guard.session_active || guard.session_generation != expected_generation {
                break;
            }
            guard.run_monitoring_tick(interval_ms);
        }
    });
}

fn sync_autostart(app: &AppHandle, enabled: bool) {
    let autolaunch = app.autolaunch();
    if enabled {
        let _ = autolaunch.enable();
    } else {
        let _ = autolaunch.disable();
    }
}

#[tauri::command]
async fn start_session(
    state: State<'_, AppState>,
    settings: Option<SessionStartSettings>,
) -> Result<StartSessionResult, String> {
    let manager_arc = Arc::clone(&state.focus_manager);
    let (res, loop_cfg) = {
        let mut guard = manager_arc.lock().await;
        guard.start_session(settings.unwrap_or_default())
    };
    if let Some((interval_ms, gen)) = loop_cfg {
        spawn_monitoring_loop(manager_arc, interval_ms, gen);
    }
    Ok(res)
}

#[tauri::command]
async fn stop_session(state: State<'_, AppState>) -> Result<StopSessionResult, String> {
    let mut guard = state.focus_manager.lock().await;
    Ok(guard.stop_session())
}

#[tauri::command]
async fn get_session_status(state: State<'_, AppState>) -> Result<SessionStatus, String> {
    let guard = state.focus_manager.lock().await;
    Ok(guard.get_session_status())
}

#[tauri::command]
async fn get_session_stats(state: State<'_, AppState>) -> Result<Vec<SessionSummary>, String> {
    let guard = state.focus_manager.lock().await;
    Ok(guard.get_session_stats())
}

#[tauri::command]
async fn scan_apps(state: State<'_, AppState>) -> Result<ScanResult, String> {
    let manager_arc = Arc::clone(&state.focus_manager);
    let mut guard = manager_arc.lock().await;
    Ok(guard.scanner.scan_for_apps())
}

#[tauri::command]
async fn search_apps(state: State<'_, AppState>, query: String) -> Result<Vec<AppInfo>, String> {
    let mut guard = state.focus_manager.lock().await;
    Ok(guard.scanner.search_apps(&query))
}

#[tauri::command]
async fn get_installed_apps(state: State<'_, AppState>) -> Result<ScanResult, String> {
    let mut guard = state.focus_manager.lock().await;
    Ok(guard.scanner.scan_for_apps())
}

#[tauri::command]
async fn browse_system_apps(state: State<'_, AppState>) -> Result<ScanResult, String> {
    let mut guard = state.focus_manager.lock().await;
    Ok(guard.scanner.scan_for_apps())
}

#[tauri::command]
async fn get_office_apps() -> Result<Vec<AppInfo>, String> {
    let names = [
        "Microsoft Word",
        "Microsoft Excel",
        "Microsoft PowerPoint",
        "Microsoft Outlook",
        "Microsoft OneNote",
        "Microsoft Teams",
        "Microsoft Access",
        "Microsoft 365 Copilot",
    ];
    Ok(names
        .into_iter()
        .map(|name| AppInfo {
            name: name.to_string(),
            app_type: "Microsoft Office & Business".to_string(),
            executable: String::new(),
            path: String::new(),
            publisher: "Microsoft".to_string(),
            category: None,
        })
        .collect())
}

#[tauri::command]
async fn get_app_lists(state: State<'_, AppState>) -> Result<AppLists, String> {
    let guard = state.focus_manager.lock().await;
    Ok(guard.get_app_lists())
}

#[tauri::command]
async fn add_blocked_website(
    state: State<'_, AppState>,
    website_url: String,
) -> Result<ActionResult, String> {
    let mut guard = state.focus_manager.lock().await;
    Ok(guard.add_blocked_website(&website_url))
}

#[tauri::command]
async fn remove_blocked_website(
    state: State<'_, AppState>,
    website_url: String,
) -> Result<ActionResult, String> {
    let mut guard = state.focus_manager.lock().await;
    Ok(guard.remove_blocked_website(&website_url))
}

#[tauri::command]
async fn get_website_bridge_status(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<WebsiteBridgeStatus, String> {
    let packaged_path = app
        .path()
        .resource_dir()
        .map_err(|error| error.to_string())?
        .join("browser-extension");
    let extension_path = if packaged_path.is_dir() {
        packaged_path
    } else {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."))
            .join("browser-extension")
    };
    Ok(WebsiteBridgeStatus {
        available: state.website_bridge_available,
        endpoint: website_bridge::WEBSITE_BRIDGE_ENDPOINT.to_string(),
        extension_path: extension_path.to_string_lossy().to_string(),
    })
}

#[tauri::command]
async fn add_app_manually(
    state: State<'_, AppState>,
    app_name: String,
    category: Option<String>,
    app_type: Option<String>,
) -> Result<ManualAppResult, String> {
    let mut guard = state.focus_manager.lock().await;
    Ok(guard.add_app_manually(
        &app_name,
        app_type.as_deref().unwrap_or("User Added"),
        category.as_deref().unwrap_or("selected"),
    ))
}

#[tauri::command]
async fn remove_app(state: State<'_, AppState>, app_name: String) -> Result<ActionResult, String> {
    let mut guard = state.focus_manager.lock().await;
    Ok(guard.remove_app(&app_name))
}

#[tauri::command]
async fn add_app_from_file(
    state: State<'_, AppState>,
    file_path: String,
    category: Option<String>,
) -> Result<AppFileResult, String> {
    let mut guard = state.focus_manager.lock().await;
    Ok(guard.add_app_from_file(&file_path, category.as_deref().unwrap_or("selected")))
}

#[tauri::command]
async fn add_app_by_package(
    state: State<'_, AppState>,
    package_name: String,
    category: Option<String>,
) -> Result<AppFileResult, String> {
    let guard = state.focus_manager.lock().await;
    Ok(guard
        .scanner
        .add_app_by_package_name(&package_name, category.as_deref().unwrap_or("selected")))
}

#[tauri::command]
async fn handle_app_approval(
    state: State<'_, AppState>,
    request_id: String,
    approved: bool,
) -> Result<ApprovalResult, String> {
    let mut guard = state.focus_manager.lock().await;
    Ok(guard.handle_app_approval_response(&request_id, approved))
}

#[tauri::command]
async fn clear_all_data(state: State<'_, AppState>) -> Result<ActionResult, String> {
    let mut guard = state.focus_manager.lock().await;
    Ok(guard.clear_all_data())
}

#[tauri::command]
async fn load_data(state: State<'_, AppState>) -> Result<ActionResult, String> {
    let mut guard = state.focus_manager.lock().await;
    Ok(guard.load_data())
}

#[tauri::command]
async fn save_data(state: State<'_, AppState>) -> Result<ActionResult, String> {
    let guard = state.focus_manager.lock().await;
    Ok(guard.save_data())
}

#[tauri::command]
async fn get_settings(state: State<'_, AppState>) -> Result<FocusSettings, String> {
    let guard = state.focus_manager.lock().await;
    Ok(guard.get_settings())
}

#[tauri::command]
async fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: FocusSettings,
) -> Result<SettingsResult, String> {
    let auto_start = settings.auto_start;
    let res = {
        let mut guard = state.focus_manager.lock().await;
        guard.save_settings(settings)
    };
    if res.success {
        sync_autostart(&app, auto_start);
    }
    Ok(res)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct OpenDialogResult {
    canceled: bool,
    file_paths: Vec<String>,
}

#[tauri::command]
async fn show_open_dialog(
    app: AppHandle,
    title: Option<String>,
) -> Result<OpenDialogResult, String> {
    let dialog_title = title.unwrap_or_else(|| "Select Application File".to_string());
    let mut builder = app.dialog().file().set_title(&dialog_title);

    #[cfg(target_os = "windows")]
    {
        builder = builder
            .add_filter("Applications & Executables", &["exe", "lnk", "bat", "cmd"])
            .add_filter("All Files", &["*"]);
    }
    #[cfg(target_os = "macos")]
    {
        builder = builder
            .add_filter("Applications", &["app"])
            .add_filter("All Files", &["*"]);
    }
    #[cfg(target_os = "linux")]
    {
        builder = builder
            .add_filter(
                "Applications & Desktop Entries",
                &["desktop", "AppImage", "sh"],
            )
            .add_filter("All Files", &["*"]);
    }

    let picked = builder.blocking_pick_files();
    match picked {
        Some(paths) => {
            let file_paths = paths
                .into_iter()
                .filter_map(|fp| fp.into_path().ok())
                .map(|p| p.to_string_lossy().to_string())
                .collect();
            Ok(OpenDialogResult {
                canceled: false,
                file_paths,
            })
        }
        None => Ok(OpenDialogResult {
            canceled: true,
            file_paths: Vec::new(),
        }),
    }
}

#[tauri::command]
async fn export_session_data(
    app: AppHandle,
    json_content: String,
    default_name: String,
) -> Result<ActionResult, String> {
    let picked = app
        .dialog()
        .file()
        .set_title("Export Focus Data (JSON)")
        .set_file_name(&default_name)
        .add_filter("JSON Files", &["json"])
        .blocking_save_file();

    match picked {
        Some(fp) => match fp.into_path() {
            Ok(path) => match std::fs::write(&path, json_content) {
                Ok(_) => Ok(ActionResult {
                    success: true,
                    error: None,
                    message: Some(path.to_string_lossy().to_string()),
                }),
                Err(e) => Ok(ActionResult {
                    success: false,
                    error: Some(e.to_string()),
                    message: None,
                }),
            },
            Err(e) => Ok(ActionResult {
                success: false,
                error: Some(e.to_string()),
                message: None,
            }),
        },
        None => Ok(ActionResult {
            success: false,
            error: Some("Export canceled".to_string()),
            message: None,
        }),
    }
}

#[tauri::command]
async fn open_external(app: AppHandle, url: String) -> Result<(), String> {
    app.opener()
        .open_url(&url, None::<&str>)
        .map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .setup(|app| {
            let app_handle = app.handle().clone();
            let data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| PathBuf::from("."));
            let data_path = data_dir.join("focus-app-data.json");
            let fallback_path = app
                .path()
                .resource_dir()
                .ok()
                .map(|r| r.join("data").join("appData.json"));

            let platform: Arc<dyn PlatformBackend> = Arc::new(SystemPlatform);
            let ui: Arc<dyn UiBridge> = Arc::new(TauriUiBridge {
                app_handle: app_handle.clone(),
            });

            let mut fm = FocusManager::new(platform, ui, data_path, fallback_path);
            let _ = fm.load_data();
            let auto_start = fm.settings.auto_start;

            let shared = Arc::new(Mutex::new(fm));
            let website_bridge_available =
                match website_bridge::start_website_bridge(Arc::clone(&shared)) {
                    Ok(()) => true,
                    Err(error) => {
                        eprintln!("{error}");
                        false
                    }
                };
            app.manage(AppState {
                focus_manager: Arc::clone(&shared),
                website_bridge_available,
            });

            sync_autostart(&app_handle, auto_start);

            if let Some(window) = app.get_webview_window("main") {
                let win_clone = window.clone();
                let fm_clone = Arc::clone(&shared);
                window.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let manager = Arc::clone(&fm_clone);
                        let closing_window = win_clone.clone();
                        tauri::async_runtime::spawn(async move {
                            let mut guard = manager.lock().await;
                            if guard.session_active {
                                let result = guard.stop_session();
                                if !result.success {
                                    eprintln!(
                                        "Could not end the focus session on window close: {}",
                                        result.error.as_deref().unwrap_or("unknown error")
                                    );
                                }
                            } else {
                                drop(guard);
                                if let Err(error) = closing_window.destroy() {
                                    eprintln!("Could not close the Locked-In window: {error}");
                                }
                            }
                        });
                    }
                });
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            start_session,
            stop_session,
            get_session_status,
            get_session_stats,
            scan_apps,
            search_apps,
            get_installed_apps,
            browse_system_apps,
            get_office_apps,
            get_app_lists,
            add_blocked_website,
            remove_blocked_website,
            get_website_bridge_status,
            add_app_manually,
            remove_app,
            add_app_from_file,
            add_app_by_package,
            handle_app_approval,
            clear_all_data,
            load_data,
            save_data,
            get_settings,
            save_settings,
            show_open_dialog,
            export_session_data,
            open_external,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app_handle, event| {
            if let tauri::RunEvent::ExitRequested { .. } = event {
                let state = app_handle.state::<AppState>();
                let fm = Arc::clone(&state.focus_manager);
                tauri::async_runtime::block_on(async {
                    let mut guard = fm.lock().await;
                    if guard.session_active {
                        let _ = guard.stop_session();
                    }
                });
            }
        });
}
