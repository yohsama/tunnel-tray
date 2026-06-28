use crate::config;
use std::{path::Path, process::Command};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

const CREATE_NO_WINDOW: u32 = 0x08000000;

pub fn open_config_file() -> Result<(), String> {
    let path = config::ensure_config_exists()?;
    open_file(&path)
}

pub fn open_config_dir() -> Result<(), String> {
    let path = config::ensure_config_exists()?;
    let dir = path
        .parent()
        .ok_or_else(|| format!("无法定位配置目录：{}", path.display()))?;
    open_dir(dir)
}

fn open_file(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        Command::new("notepad.exe")
            .arg(path)
            .spawn()
            .map_err(|err| format!("无法打开配置文件：{err}"))?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg("-t")
            .arg(path)
            .spawn()
            .map_err(|err| format!("无法打开配置文件：{err}"))?;
        Ok(())
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map_err(|err| format!("无法打开配置文件：{err}"))?;
        Ok(())
    }
}

fn open_dir(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let mut command = Command::new("explorer.exe");
        command.arg(path);
        command.creation_flags(CREATE_NO_WINDOW);
        command
            .spawn()
            .map_err(|err| format!("无法打开配置目录：{err}"))?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(path)
            .spawn()
            .map_err(|err| format!("无法打开配置目录：{err}"))?;
        Ok(())
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map_err(|err| format!("无法打开配置目录：{err}"))?;
        Ok(())
    }
}
