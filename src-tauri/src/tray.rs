use crate::{app_state::AppState, shell};
use tauri::{
    menu::{Menu, MenuItem, Submenu},
    tray::TrayIconBuilder,
    App, Manager,
};

pub fn create(app: &mut App) -> tauri::Result<()> {
    let menu = {
        let state = app.state::<AppState>();
        build_menu(app, &state)?
    };

    let mut builder = TrayIconBuilder::new()
        .tooltip("Tunnel Tray")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => show_main_window(app),
            "start_all" => {
                let state = app.state::<AppState>();
                let config = state.current_config();
                let errors = state.manager.start_all(config.tunnels, app.clone());
                if !errors.is_empty() {
                    state
                        .manager
                        .push_log(app, format!("部分 tunnel 启动失败：{}", errors.join("; ")));
                }
            }
            "stop_all" => {
                let state = app.state::<AppState>();
                let _ = state.manager.stop_all(app.clone());
            }
            "config_file" => {
                if let Err(err) = shell::open_config_file() {
                    app.state::<AppState>()
                        .manager
                        .push_log(app, format!("打开配置文件失败：{}", err));
                }
            }
            "config_dir" => {
                if let Err(err) = shell::open_config_dir() {
                    app.state::<AppState>()
                        .manager
                        .push_log(app, format!("打开配置目录失败：{}", err));
                }
            }
            "quit" => {
                let state = app.state::<AppState>();
                let _ = state.manager.stop_all(app.clone());
                app.exit(0);
            }
            id => {
                if let Some(name) = id.strip_prefix("tray_start:") {
                    let state = app.state::<AppState>();
                    let config = state.current_config();
                    if let Some(tunnel) = config.tunnels.iter().find(|t| t.name == name) {
                        let _ = state.manager.start(tunnel.clone(), app.clone());
                    }
                } else if let Some(name) = id.strip_prefix("tray_stop:") {
                    let state = app.state::<AppState>();
                    let _ = state.manager.stop(name, app.clone());
                }
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    let tray_icon = builder.build(app)?;

    // Store tray handle for later menu updates
    if let Ok(mut handle) = app.state::<AppState>().tray_handle.lock() {
        *handle = Some(tray_icon);
    }

    Ok(())
}

pub fn rebuild_tray_menu(app: &tauri::AppHandle) {
    let state = app.state::<AppState>();
    let menu = match build_menu(app, &state) {
        Ok(menu) => menu,
        Err(_) => return,
    };

    {
        let handle_guard = state.tray_handle.lock();
        if let Ok(guard) = handle_guard {
            if let Some(tray) = guard.as_ref() {
                let _ = tray.set_menu(Some(menu));
            }
        }
    }
}

fn build_menu<R: tauri::Runtime>(app: &impl Manager<R>, state: &AppState) -> tauri::Result<Menu<R>> {
    let show = MenuItem::with_id(app, "show", "显示", true, None::<&str>)?;
    let start_all = MenuItem::with_id(app, "start_all", "全部打开", true, None::<&str>)?;
    let stop_all = MenuItem::with_id(app, "stop_all", "全部关闭", true, None::<&str>)?;

    let tunnel_menu = build_tunnel_submenu(app, state)?;

    let config_file = MenuItem::with_id(app, "config_file", "编辑配置", true, None::<&str>)?;
    let config_dir = MenuItem::with_id(app, "config_dir", "配置目录", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;

    Menu::with_items(
        app,
        &[&show, &start_all, &stop_all, &tunnel_menu, &config_file, &config_dir, &quit],
    )
}

fn build_tunnel_submenu<R: tauri::Runtime>(app: &impl Manager<R>, state: &AppState) -> tauri::Result<Submenu<R>> {
    let snapshots = state.manager.snapshots();
    let config = state.current_config();

    let mut items: Vec<MenuItem<R>> = Vec::new();

    // First, list all configured tunnels with their runtime state
    for tunnel in &config.tunnels {
        let snap = snapshots.iter().find(|s| s.name == tunnel.name);
        let (action_id, label) = match snap {
            Some(s) if s.state == "running" => (format!("tray_stop:{}", tunnel.name), format!("{}  ● 运行中", tunnel.name)),
            Some(s) if s.state == "starting" || s.state == "reconnecting" => (format!("tray_stop:{}", tunnel.name), format!("{}  ◌ 启动中...", tunnel.name)),
            Some(_) => (format!("tray_start:{}", tunnel.name), format!("{}  ○ 已停止", tunnel.name)),
            None => (format!("tray_start:{}", tunnel.name), format!("{}  ○ 未运行", tunnel.name)),
        };
        let item = MenuItem::with_id(app, &action_id, label, true, None::<&str>)?;
        items.push(item);
    }

    // If no tunnels configured, show a placeholder
    if items.is_empty() {
        let placeholder = MenuItem::with_id(app, "tunnels_none", "（无隧道配置）", false, None::<&str>)?;
        items.push(placeholder);
    }

    let refs: Vec<&dyn tauri::menu::IsMenuItem<R>> = items.iter().map(|i| i as &dyn tauri::menu::IsMenuItem<R>).collect();
    Submenu::with_items(app, "Tunnels", true, &refs)
}

pub fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}
