use crate::{
    app_state::AppState,
    config as config_service,
    models::{AppConfig, AppStateResponse, SshInfo},
    shell,
    tunnel,
};
use tauri::{AppHandle, Manager, State};

#[tauri::command]
pub fn get_app_state(state: State<'_, AppState>) -> Result<AppStateResponse, String> {
    let config = state.reload_config()?;
    Ok(AppStateResponse {
        config_path: config_service::resolve_config_path().display().to_string(),
        config,
        runtime: state.manager.snapshots(),
        logs: state.manager.logs(),
        ssh: tunnel::ssh_status_fast(),
    })
}

#[tauri::command]
pub fn save_config(config: AppConfig, state: State<'_, AppState>, app: AppHandle) -> Result<AppConfig, String> {
    let path = config_service::save_config(&config)?;
    let next = config_service::load_config()?;
    state.set_config(next.clone());
    state.manager.reconcile(next.tunnels.clone(), app.clone())?;
    state
        .manager
        .push_log(&app, format!("配置已保存：{}", path.display()));
    Ok(next)
}

#[tauri::command]
pub fn reload_config(state: State<'_, AppState>, app: AppHandle) -> Result<AppConfig, String> {
    let config = state.reload_config()?;
    state.manager.reconcile(config.tunnels.clone(), app.clone())?;
    state.manager.push_log(&app, "配置已重新载入。".into());
    Ok(config)
}

#[tauri::command]
pub fn start_tunnel(name: String, state: State<'_, AppState>, app: AppHandle) -> Result<(), String> {
    let config = state.reload_config()?;
    let tunnel = config
        .tunnels
        .into_iter()
        .find(|tunnel| tunnel.name == name)
        .ok_or_else(|| format!("未找到 tunnel：{}", name))?;
    state.manager.start(tunnel, app)
}

#[tauri::command]
pub fn stop_tunnel(name: String, state: State<'_, AppState>, app: AppHandle) -> Result<(), String> {
    state.manager.stop(&name, app)
}

#[tauri::command]
pub fn start_all(state: State<'_, AppState>, app: AppHandle) -> Result<Vec<String>, String> {
    let config = state.reload_config()?;
    Ok(state.manager.start_all(config.tunnels, app))
}

#[tauri::command]
pub fn stop_all(state: State<'_, AppState>, app: AppHandle) -> Result<(), String> {
    state.manager.stop_all(app)
}

#[tauri::command]
pub fn open_config_file() -> Result<(), String> {
    shell::open_config_file()
}

#[tauri::command]
pub fn open_config_dir() -> Result<(), String> {
    shell::open_config_dir()
}

#[tauri::command]
pub fn check_ssh() -> SshInfo {
    tunnel::check_ssh()
}

#[tauri::command]
pub fn minimize_window(app: AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "主窗口未找到".to_string())?;
    window.minimize().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn toggle_maximize_window(app: AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "主窗口未找到".to_string())?;
    if window.is_maximized().unwrap_or(false) {
        window.unmaximize().map_err(|e| e.to_string())
    } else {
        window.maximize().map_err(|e| e.to_string())
    }
}

#[tauri::command]
pub fn close_window(app: AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "主窗口未找到".to_string())?;
    window.close().map_err(|e| e.to_string())
}
