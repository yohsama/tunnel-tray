use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct AppConfig {
    #[serde(default)]
    pub tunnels: Vec<TunnelConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TunnelConfig {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub local: String,
    #[serde(default)]
    pub remote: String,
    #[serde(default = "default_mode")]
    pub mode: String,
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub user: String,
    #[serde(default)]
    pub port: u16,
    #[serde(default)]
    pub identity: String,
    #[serde(default)]
    pub group: String,
    #[serde(default = "default_keep_alive")]
    pub keep_alive: u64,
}

impl Default for TunnelConfig {
    fn default() -> Self {
        Self {
            name: String::new(),
            local: String::new(),
            remote: String::new(),
            mode: default_mode(),
            host: String::new(),
            user: String::new(),
            port: 0,
            identity: String::new(),
            group: String::new(),
            keep_alive: default_keep_alive(),
        }
    }
}

impl TunnelConfig {
    pub fn normalize(&mut self) {
        self.name = self.name.trim().to_string();
        self.local = self.local.trim().to_string();
        self.remote = self.remote.trim().to_string();
        self.mode = if self.mode.trim().is_empty() {
            default_mode()
        } else {
            self.mode.trim().to_ascii_lowercase()
        };
        self.host = self.host.trim().to_string();
        self.user = self.user.trim().to_string();
        self.identity = self.identity.trim().to_string();
        self.group = self.group.trim().to_string();
        if self.keep_alive == 0 {
            self.keep_alive = default_keep_alive();
        }
    }

    pub fn normalized(mut self) -> Self {
        self.normalize();
        self
    }

    pub fn validate(&mut self) -> Result<(), String> {
        self.normalize();
        if self.name.is_empty() {
            return Err("名称不能为空。".into());
        }
        if self.local.is_empty() {
            return Err("监听端口不能为空。".into());
        }
        if self.host.is_empty() {
            return Err("SSH 主机不能为空。".into());
        }
        if !known_modes().contains(&self.mode.as_str()) {
            return Err(format!("未知模式：{}", self.mode));
        }
        if matches!(self.mode.as_str(), "local" | "remote") && self.remote.is_empty() {
            return Err(format!("{} 模式需要填写远程地址。", self.mode));
        }
        if self.keep_alive < 5 {
            return Err("Keep-alive 至少为 5 秒。".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct TunnelRuntimeSnapshot {
    pub name: String,
    pub state: String,
    pub process_id: Option<u32>,
    pub started_at: Option<String>,
    pub last_error: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LogEntry {
    pub timestamp: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SshInfo {
    pub found: bool,
    pub path: String,
    pub version: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppStateResponse {
    pub config_path: String,
    pub config: AppConfig,
    pub runtime: Vec<TunnelRuntimeSnapshot>,
    pub logs: Vec<LogEntry>,
    pub ssh: SshInfo,
}

pub fn default_mode() -> String {
    "local".to_string()
}

pub fn default_keep_alive() -> u64 {
    120
}

pub fn known_modes() -> &'static [&'static str] {
    &["local", "socks", "remote", "socks-remote"]
}
