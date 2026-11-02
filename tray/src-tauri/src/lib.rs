mod clients;
mod config;
mod poll;
mod state;

use config::{load_config, save_config, AppConfig, AppMode};
use state::{AppState, MetricsSnapshot};
use std::sync::Arc;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, State, WebviewWindow};

#[derive(serde::Serialize)]
struct ConnectionTestResult {
    ok: bool,
    message: String,
}

#[tauri::command]
fn get_config(state: State<'_, Arc<AppState>>) -> AppConfig {
    state.get_config()
}

#[tauri::command]
fn get_snapshot(state: State<'_, Arc<AppState>>) -> Option<MetricsSnapshot> {
    state.get_snapshot()
}

#[tauri::command]
fn save_app_config(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    config: AppConfig,
) -> Result<(), String> {
    save_config(&app, &config)?;
    state.update_config(config);
    let _ = app.emit("config-updated", ());
    Ok(())
}

#[tauri::command]
async fn test_connection(
    mode: AppMode,
    daemon_url: String,
    aggregator_url: String,
    aggregator_token: String,
) -> ConnectionTestResult {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .expect("failed to build HTTP client");

    match mode {
        AppMode::Local => match clients::daemon::fetch_health(&client, &daemon_url).await {
            Ok(health) => ConnectionTestResult {
                ok: health.status == "ok",
                message: format!("Daemon reachable (status: {})", health.status),
            },
            Err(err) => ConnectionTestResult {
                ok: false,
                message: err.to_string(),
            },
        },
        AppMode::Fleet => {
            match clients::fleet::fetch_health(&client, &aggregator_url, &aggregator_token).await {
                Ok(health) => ConnectionTestResult {
                    ok: true,
                    message: format!("Aggregator reachable (status: {})", health.status),
                },
                Err(err) => ConnectionTestResult {
                    ok: false,
                    message: err.to_string(),
                },
            }
        }
    }
}

#[tauri::command]
fn open_docs(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let url = state.get_config().docs_url();
    tauri_plugin_opener::OpenerExt::opener(&app)
        .open_url(url, None::<&str>)
        .map_err(|e| e.to_string())
}

fn show_settings(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("settings") {
        let _ = window.show();
        let _ = window.set_focus();
        let _ = window.center();
    }
}

fn set_mode(app: &AppHandle, state: &Arc<AppState>, mode: AppMode) {
    let mut config = state.get_config();
    config.mode = mode;
    if let Err(err) = save_config(app, &config) {
        eprintln!("failed to save config: {}", err);
        return;
    }
    state.update_config(config);
    let _ = app.emit("config-updated", ());
}

fn build_tray_menu(app: &AppHandle) -> Result<Menu<tauri::Wry>, tauri::Error> {
    let mode_local = MenuItem::with_id(
        app,
        "mode_local",
        "Local (this machine)",
        true,
        None::<&str>,
    )?;
    let mode_fleet =
        MenuItem::with_id(app, "mode_fleet", "Fleet (aggregator)", true, None::<&str>)?;
    let mode_menu = Submenu::with_items(app, "Switch mode", true, &[&mode_local, &mode_fleet])?;

    let settings = MenuItem::with_id(app, "settings", "Settings…", true, None::<&str>)?;
    let docs = MenuItem::with_id(app, "open_docs", "Open API / dashboard", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;

    Menu::with_items(app, &[&mode_menu, &settings, &docs, &separator, &quit])
}

fn handle_menu_event(app: &AppHandle, state: &Arc<AppState>, id: &str) {
    match id {
        "mode_local" => set_mode(app, state, AppMode::Local),
        "mode_fleet" => set_mode(app, state, AppMode::Fleet),
        "settings" => show_settings(app),
        "open_docs" => {
            let url = state.get_config().docs_url();
            let _ = tauri_plugin_opener::OpenerExt::opener(app).open_url(url, None::<&str>);
        }
        "quit" => app.exit(0),
        _ => {}
    }
}

fn position_popover_near_tray(window: &WebviewWindow, position: PhysicalPosition<f64>) {
    let size = window.outer_size().unwrap_or_default();
    let x = (position.x as i32 - size.width as i32 / 2).max(8);
    let y = (position.y as i32 + 12).max(8);
    let _ = window.set_position(PhysicalPosition::new(x, y));
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let config = load_config(app.handle());
            let (app_state, config_rx) = AppState::new(config);
            let state = Arc::new(app_state);
            app.manage(state.clone());

            let menu = build_tray_menu(app.handle())?;
            let icon = app
                .default_window_icon()
                .cloned()
                .expect("missing tray icon");

            let tray = TrayIconBuilder::new()
                .icon(icon)
                .menu(&menu)
                .tooltip("Warpt Power")
                .title("— W")
                .show_menu_on_left_click(false)
                .on_menu_event({
                    let app_handle = app.handle().clone();
                    let state = state.clone();
                    move |_, event| {
                        handle_menu_event(&app_handle, &state, event.id().as_ref());
                    }
                })
                .on_tray_icon_event({
                    move |tray, event| {
                        if let TrayIconEvent::Click {
                            button,
                            button_state,
                            position,
                            ..
                        } = event
                        {
                            if button == MouseButton::Left && button_state == MouseButtonState::Up {
                                let app = tray.app_handle();
                                if let Some(window) = app.get_webview_window("popover") {
                                    if window.is_visible().unwrap_or(false) {
                                        let _ = window.hide();
                                    } else {
                                        position_popover_near_tray(&window, position);
                                        let _ = window.show();
                                        let _ = window.set_focus();
                                    }
                                }
                            }
                        }
                    }
                })
                .build(app)?;

            poll::spawn_poll_loop(app.handle().clone(), state.clone(), config_rx, tray);

            if let Some(popover) = app.get_webview_window("popover") {
                let _ = popover.hide();
            }
            if let Some(settings) = app.get_webview_window("settings") {
                let _ = settings.hide();
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_config,
            get_snapshot,
            save_app_config,
            test_connection,
            open_docs
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
