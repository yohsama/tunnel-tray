use crate::{app_state::AppState, shell};
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    App, Manager,
};

pub fn create(app: &mut App) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "显示", true, None::<&str>)?;
    let start_all = MenuItem::with_id(app, "start_all", "全部打开", true, None::<&str>)?;
    let stop_all = MenuItem::with_id(app, "stop_all", "全部关闭", true, None::<&str>)?;
    let config_file = MenuItem::with_id(app, "config_file", "编辑配置", true, None::<&str>)?;
    let config_dir = MenuItem::with_id(app, "config_dir", "配置目录", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[&show, &start_all, &stop_all, &config_file, &config_dir, &quit],
    )?;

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
            _ => {}
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app)?;
    Ok(())
}

pub fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}
