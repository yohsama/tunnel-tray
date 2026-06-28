use crate::models::{AppConfig, TunnelConfig};
use std::{collections::HashSet, env, fs, path::PathBuf};

const CONFIG_FILE_NAME: &str = ".tunnel-tray.toml";
const CONFIG_ENV: &str = "TUNNEL_TRAY_CONFIG";

pub fn resolve_config_path() -> PathBuf {
    if let Some(value) = env::var_os(CONFIG_ENV) {
        let value = value.to_string_lossy().trim().to_string();
        if !value.is_empty() {
            return expand_path(&value);
        }
    }

    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            let portable = dir.join(CONFIG_FILE_NAME);
            if portable.exists() {
                return portable;
            }
        }
    }

    home_dir().join(CONFIG_FILE_NAME)
}

pub fn ensure_config_exists() -> Result<PathBuf, String> {
    let path = resolve_config_path();
    if !path.exists() {
        save_config(&AppConfig::default())?;
    }
    Ok(path)
}

pub fn load_config() -> Result<AppConfig, String> {
    let path = resolve_config_path();
    if !path.exists() {
        return Ok(AppConfig::default());
    }

    let text = fs::read_to_string(&path)
        .map_err(|err| format!("无法读取配置文件 {}: {err}", path.display()))?;
    let mut config: AppConfig = toml::from_str(&text)
        .map_err(|err| format!("配置文件格式错误 {}: {err}", path.display()))?;
    normalize_and_validate(&mut config)?;
    Ok(config)
}

pub fn save_config(config: &AppConfig) -> Result<PathBuf, String> {
    let mut next = config.clone();
    normalize_and_validate(&mut next)?;

    let path = resolve_config_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("无法创建配置目录 {}: {err}", parent.display()))?;
    }

    if path.exists() {
        let backup = path.with_extension("toml.bak");
        let _ = fs::copy(&path, backup);
    }

    let mut content = String::from("# Tunnel Tray configuration\n\n");
    content.push_str(
        &toml::to_string_pretty(&next).map_err(|err| format!("无法序列化配置: {err}"))?,
    );

    let temp = path.with_extension("toml.tmp");
    fs::write(&temp, content).map_err(|err| format!("无法写入配置文件 {}: {err}", temp.display()))?;
    fs::rename(&temp, &path)
        .or_else(|_| {
            fs::copy(&temp, &path)?;
            fs::remove_file(&temp)
        })
        .map_err(|err| format!("无法保存配置文件 {}: {err}", path.display()))?;

    Ok(path)
}

pub fn normalize_and_validate(config: &mut AppConfig) -> Result<(), String> {
    let mut seen = HashSet::new();
    for tunnel in &mut config.tunnels {
        tunnel.validate()?;
        if !seen.insert(tunnel.name.clone()) {
            return Err(format!("已存在同名 tunnel：{}", tunnel.name));
        }
    }
    Ok(())
}

pub fn validate_tunnel(config: &TunnelConfig) -> Result<TunnelConfig, String> {
    let mut next = config.clone();
    next.validate()?;
    Ok(next)
}

pub fn expand_path(value: &str) -> PathBuf {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return PathBuf::new();
    }

    let home = home_dir();
    let home_text = home.to_string_lossy();
    let mut expanded = trimmed
        .replace("%USERPROFILE%", &home_text)
        .replace("$HOME", &home_text);

    if let Ok(appdata) = env::var("APPDATA") {
        expanded = expanded.replace("%APPDATA%", &appdata);
    }

    if expanded == "~" {
        return home;
    }
    if let Some(rest) = expanded.strip_prefix("~/").or_else(|| expanded.strip_prefix("~\\")) {
        return home.join(rest);
    }
    PathBuf::from(expanded)
}

pub fn home_dir() -> PathBuf {
    env::var_os("USERPROFILE")
        .or_else(|| env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}
