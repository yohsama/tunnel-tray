mod app_state;
mod commands;
mod config;
mod models;
mod shell;
mod tray;
mod tunnel;

use app_state::AppState;
use std::{fs, thread, time::{Duration, SystemTime}};
use tauri::{Emitter, Listener, Manager, WindowEvent};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let state = AppState::new();
    let watcher_state = state.clone();

    tauri::Builder::default()
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            commands::get_app_state,
            commands::save_config,
            commands::reload_config,
            commands::start_tunnel,
            commands::stop_tunnel,
            commands::start_all,
            commands::stop_all,
            commands::open_config_file,
            commands::open_config_dir,
            commands::check_ssh,
            commands::minimize_window,
            commands::toggle_maximize_window,
            commands::close_window,
        ])
        .setup(move |app| {
            tray::create(app)?;
            install_close_to_tray(app);

            // Listen for runtime state changes and update tray menu
            let tray_app = app.handle().clone();
            app.handle().listen("runtime-changed", move |_event| {
                let app = tray_app.clone();
                std::thread::spawn(move || {
                    tray::rebuild_tray_menu(&app);
                });
            });

            start_config_watcher(app.handle().clone(), watcher_state.clone());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Tunnel Tray");
}

fn install_close_to_tray(app: &mut tauri::App) {
    let app_handle = app.handle().clone();
    if let Some(window) = app.get_webview_window("main") {
        window.on_window_event(move |event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                if let Some(window) = app_handle.get_webview_window("main") {
                    let _ = window.hide();
                }
            }
        });
    }
}

fn start_config_watcher(app: tauri::AppHandle, state: AppState) {
    thread::spawn(move || {
        let mut last_modified = config_modified_time();

        loop {
            thread::sleep(Duration::from_secs(2));
            let current = config_modified_time();
            if current == last_modified {
                continue;
            }
            last_modified = current;

            match state.reload_config() {
                Ok(config) => {
                    let _ = state.manager.reconcile(config.tunnels.clone(), app.clone());
                    let _ = app.emit("config-changed", config);
                    state.manager.push_log(&app, "检测到配置文件变化，已重新载入。".into());
                }
                Err(err) => {
                    state.manager.push_log(&app, format!("配置文件重新载入失败：{}", err));
                }
            }
        }
    });
}

fn config_modified_time() -> Option<SystemTime> {
    let path = config::resolve_config_path();
    fs::metadata(path).ok().and_then(|metadata| metadata.modified().ok())
}
