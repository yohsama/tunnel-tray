use crate::{config, models::{LogEntry, SshInfo, TunnelConfig, TunnelRuntimeSnapshot}};
use chrono::Local;
use std::{
    collections::{HashMap, VecDeque},
    io::{BufRead, BufReader, Read},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{mpsc, Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

const CREATE_NO_WINDOW: u32 = 0x08000000;
const STATE_CLOSED: &str = "closed";
const STATE_STARTING: &str = "starting";
const STATE_RUNNING: &str = "running";
const STATE_STOPPING: &str = "stopping";
const STATE_RECONNECTING: &str = "reconnecting";
const STATE_FAILED: &str = "failed";

#[derive(Default)]
pub struct TunnelManager {
    tunnels: Mutex<HashMap<String, Arc<Mutex<ManagedTunnel>>>>,
    logs: Mutex<VecDeque<LogEntry>>,
}

impl TunnelManager {
    pub fn start(self: &Arc<Self>, config: TunnelConfig, app: AppHandle) -> Result<(), String> {
        let config = config::validate_tunnel(&config)?;
        let name = config.name.clone();

        {
            let mut tunnels = self.tunnels.lock().map_err(lock_error)?;
            if let Some(existing) = tunnels.get(&name) {
                let snapshot = existing.lock().map_err(lock_error)?.snapshot();
                if is_active(&snapshot.state) {
                    return Err(format!("{} 已经在运行。", name));
                }
            }

            tunnels.insert(
                name.clone(),
                Arc::new(Mutex::new(ManagedTunnel::new(config.clone()))),
            );
        }

        let managed = self
            .get_managed(&name)?
            .ok_or_else(|| format!("{} 状态初始化失败。", name))?;
        let manager = Arc::clone(self);
        let app_for_thread = app.clone();
        let (tx, rx) = mpsc::channel::<Result<(), String>>();

        thread::spawn(move || {
            manager.worker_loop(managed, app_for_thread, tx);
        });

        rx.recv_timeout(Duration::from_secs(5))
            .map_err(|_| format!("{} 启动超时。", name))?
    }

    pub fn stop(&self, name: &str, app: AppHandle) -> Result<(), String> {
        let managed = {
            let mut tunnels = self.tunnels.lock().map_err(lock_error)?;
            tunnels.remove(name)
        };

        let Some(managed) = managed else {
            return Ok(());
        };

        let pid = {
            let mut tunnel = managed.lock().map_err(lock_error)?;
            tunnel.stop_requested = true;
            tunnel.state = STATE_STOPPING.to_string();
            tunnel.process_id
        };

        emit_runtime(&app, &managed);
        if let Some(pid) = pid {
            let _ = kill_process_tree(pid);
        }

        {
            let mut tunnel = managed.lock().map_err(lock_error)?;
            tunnel.process_id = None;
            tunnel.state = STATE_CLOSED.to_string();
        }
        emit_runtime(&app, &managed);
        self.push_log(&app, format!("{} 已停止。", name));
        Ok(())
    }

    pub fn start_all(self: &Arc<Self>, configs: Vec<TunnelConfig>, app: AppHandle) -> Vec<String> {
        let mut errors = Vec::new();
        for config in configs {
            let name = config.name.clone();
            if name.trim().is_empty() {
                continue;
            }
            if self.is_active(&name) {
                continue;
            }
            if let Err(err) = self.start(config, app.clone()) {
                errors.push(format!("{name}: {err}"));
            }
        }
        errors
    }

    pub fn stop_all(&self, app: AppHandle) -> Result<(), String> {
        let names = {
            let tunnels = self.tunnels.lock().map_err(lock_error)?;
            tunnels.keys().cloned().collect::<Vec<_>>()
        };
        for name in names {
            let _ = self.stop(&name, app.clone());
        }
        Ok(())
    }

    pub fn reconcile(self: &Arc<Self>, configs: Vec<TunnelConfig>, app: AppHandle) -> Result<(), String> {
        let next = configs
            .into_iter()
            .map(|config| (config.name.clone(), config.normalized()))
            .collect::<HashMap<_, _>>();

        let running = {
            let tunnels = self.tunnels.lock().map_err(lock_error)?;
            tunnels
                .iter()
                .filter_map(|(name, managed)| {
                    let snapshot = managed.lock().ok()?.snapshot();
                    is_active(&snapshot.state).then(|| name.clone())
                })
                .collect::<Vec<_>>()
        };

        for name in running {
            match next.get(&name) {
                None => {
                    let _ = self.stop(&name, app.clone());
                    self.push_log(&app, format!("配置已删除，已停止 {}。", name));
                }
                Some(next_config) => {
                    let changed = self
                        .get_managed(&name)?
                        .and_then(|managed| managed.lock().ok().map(|t| t.config != *next_config))
                        .unwrap_or(false);
                    if changed {
                        self.push_log(&app, format!("配置已变化，正在重启 {}。", name));
                        let _ = self.stop(&name, app.clone());
                        let _ = self.start(next_config.clone(), app.clone());
                    }
                }
            }
        }
        Ok(())
    }

    pub fn snapshots(&self) -> Vec<TunnelRuntimeSnapshot> {
        let Ok(tunnels) = self.tunnels.lock() else {
            return Vec::new();
        };
        let mut snapshots = tunnels
            .values()
            .filter_map(|managed| managed.lock().ok().map(|tunnel| tunnel.snapshot()))
            .collect::<Vec<_>>();
        snapshots.sort_by(|a, b| a.name.cmp(&b.name));
        snapshots
    }

    pub fn logs(&self) -> Vec<LogEntry> {
        self.logs
            .lock()
            .map(|logs| logs.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn is_active(&self, name: &str) -> bool {
        self.get_managed(name)
            .ok()
            .flatten()
            .and_then(|managed| managed.lock().ok().map(|t| is_active(&t.state)))
            .unwrap_or(false)
    }

    pub fn push_log(&self, app: &AppHandle, message: String) {
        let entry = LogEntry {
            timestamp: Local::now().format("%H:%M:%S").to_string(),
            message,
        };

        if let Ok(mut logs) = self.logs.lock() {
            logs.push_back(entry.clone());
            while logs.len() > 300 {
                logs.pop_front();
            }
        }
        let _ = app.emit("log-entry", entry);
    }

    fn worker_loop(
        self: Arc<Self>,
        managed: Arc<Mutex<ManagedTunnel>>,
        app: AppHandle,
        ready: mpsc::Sender<Result<(), String>>,
    ) {
        let mut initial_response_sent = false;
        let mut restart_attempt = 0_u32;
        let mut delay = Duration::from_secs(1);

        loop {
            if is_stop_requested(&managed) {
                set_state(&app, &managed, STATE_CLOSED, "");
                return;
            }

            let state = if restart_attempt == 0 {
                STATE_STARTING
            } else {
                STATE_RECONNECTING
            };
            set_state(&app, &managed, state, "");

            let config = match managed.lock() {
                Ok(tunnel) => tunnel.config.clone(),
                Err(_) => {
                    let _ = ready.send(Err("内部状态锁定失败。".into()));
                    return;
                }
            };

            let mut child = match spawn_ssh_process(&config) {
                Ok(child) => child,
                Err(err) => {
                    set_state(&app, &managed, STATE_FAILED, &err);
                    if !initial_response_sent {
                        let _ = ready.send(Err(err.clone()));
                    }
                    self.push_log(&app, format!("{} 启动失败：{}", config.name, err));
                    return;
                }
            };

            let pid = child.id();
            {
                if let Ok(mut tunnel) = managed.lock() {
                    tunnel.process_id = Some(pid);
                    tunnel.started_at = Some(Local::now().to_rfc3339());
                    tunnel.last_error.clear();
                    tunnel.recent_errors.clear();
                }
            }
            emit_runtime(&app, &managed);

            if let Some(stdout) = child.stdout.take() {
                spawn_output_reader(stdout, false, Arc::clone(&self), Arc::clone(&managed), app.clone());
            }
            if let Some(stderr) = child.stderr.take() {
                spawn_output_reader(stderr, true, Arc::clone(&self), Arc::clone(&managed), app.clone());
            }

            match wait_for_startup(&mut child, &managed) {
                Ok(()) => {
                    set_state(&app, &managed, STATE_RUNNING, "");
                    self.push_log(&app, format!("{} 已启动，PID={}。", config.name, pid));
                    if !initial_response_sent {
                        initial_response_sent = true;
                        let _ = ready.send(Ok(()));
                    }
                }
                Err(err) => {
                    let last_error = effective_error(&managed, &err);
                    set_state(&app, &managed, STATE_RECONNECTING, &last_error);
                    if !initial_response_sent {
                        initial_response_sent = true;
                        let _ = ready.send(Err(last_error.clone()));
                    }

                    if restart_attempt >= 5 || is_stop_requested(&managed) {
                        set_state(&app, &managed, STATE_FAILED, &last_error);
                        return;
                    }
                    restart_attempt += 1;
                    thread::sleep(delay);
                    delay = Duration::from_secs((delay.as_secs() * 2).min(30));
                    continue;
                }
            }

            let exit_result = child.wait();
            {
                if let Ok(mut tunnel) = managed.lock() {
                    tunnel.process_id = None;
                }
            }

            if is_stop_requested(&managed) {
                set_state(&app, &managed, STATE_CLOSED, "");
                return;
            }

            let exit_message = match exit_result {
                Ok(status) => format!("ssh.exe 已退出，状态：{}。", status),
                Err(err) => format!("ssh.exe 等待失败：{}。", err),
            };
            let message = effective_error(&managed, &exit_message);
            self.push_log(&app, format!("{} 连接断开：{}", config.name, message));

            if restart_attempt >= 5 {
                set_state(&app, &managed, STATE_FAILED, &message);
                self.push_log(&app, format!("{} 自动重连已停止。", config.name));
                return;
            }

            restart_attempt += 1;
            set_state(&app, &managed, STATE_RECONNECTING, &message);
            thread::sleep(delay);
            delay = Duration::from_secs((delay.as_secs() * 2).min(30));
        }
    }

    fn get_managed(&self, name: &str) -> Result<Option<Arc<Mutex<ManagedTunnel>>>, String> {
        Ok(self.tunnels.lock().map_err(lock_error)?.get(name).cloned())
    }
}

struct ManagedTunnel {
    config: TunnelConfig,
    state: String,
    process_id: Option<u32>,
    started_at: Option<String>,
    last_error: String,
    recent_errors: VecDeque<String>,
    stop_requested: bool,
}

impl ManagedTunnel {
    fn new(config: TunnelConfig) -> Self {
        Self {
            config,
            state: STATE_STARTING.to_string(),
            process_id: None,
            started_at: None,
            last_error: String::new(),
            recent_errors: VecDeque::new(),
            stop_requested: false,
        }
    }

    fn snapshot(&self) -> TunnelRuntimeSnapshot {
        TunnelRuntimeSnapshot {
            name: self.config.name.clone(),
            state: self.state.clone(),
            process_id: self.process_id,
            started_at: self.started_at.clone(),
            last_error: self.last_error.clone(),
        }
    }
}

fn spawn_ssh_process(config: &TunnelConfig) -> Result<Child, String> {
    let ssh = find_ssh_executable();
    let (target, user, port) = normalize_target(config)?;
    let mut command = Command::new(&ssh);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .arg("-N")
        .arg("-T")
        .arg("-o")
        .arg("ExitOnForwardFailure=yes")
        .arg("-o")
        .arg(format!("ServerAliveInterval={}", config.keep_alive))
        .arg("-o")
        .arg("ServerAliveCountMax=3")
        .arg("-o")
        .arg("BatchMode=yes")
        .arg("-o")
        .arg("StrictHostKeyChecking=accept-new");

    #[cfg(target_os = "windows")]
    command.creation_flags(CREATE_NO_WINDOW);

    if let Some(user) = user {
        command.arg("-l").arg(user);
    }
    if let Some(port) = port {
        command.arg("-p").arg(port.to_string());
    }
    if !config.identity.trim().is_empty() {
        command.arg("-i").arg(config::expand_path(&config.identity));
    }

    match config.mode.as_str() {
        "local" => {
            command
                .arg("-L")
                .arg(format!("{}:{}", normalize_listen_address(&config.local)?, config.remote));
        }
        "socks" => {
            command.arg("-D").arg(normalize_listen_address(&config.local)?);
        }
        "remote" => {
            command
                .arg("-R")
                .arg(format!("{}:{}", normalize_listen_address(&config.local)?, config.remote));
        }
        "socks-remote" => {
            command.arg("-R").arg(normalize_listen_address(&config.local)?);
        }
        other => return Err(format!("未知模式：{}", other)),
    }

    command.arg(target);
    command
        .spawn()
        .map_err(|err| format!("无法启动 {}：{}", ssh.display(), err))
}

fn normalize_listen_address(local: &str) -> Result<String, String> {
    let value = local.trim();
    if value.is_empty() {
        return Err("监听端口不能为空。".into());
    }
    if value.chars().all(|ch| ch.is_ascii_digit()) {
        Ok(format!("127.0.0.1:{value}"))
    } else {
        Ok(value.to_string())
    }
}

fn normalize_target(config: &TunnelConfig) -> Result<(String, Option<String>, Option<u16>), String> {
    let mut host = config.host.trim().to_string();
    if host.is_empty() {
        return Err("SSH 主机不能为空。".into());
    }

    let mut user = (!config.user.trim().is_empty()).then(|| config.user.trim().to_string());
    let mut port = (config.port > 0).then_some(config.port);

    if let Some(at) = host.find('@') {
        if at > 0 && user.is_none() {
            user = Some(host[..at].to_string());
        }
        host = host[(at + 1)..].to_string();
    }

    if !host.starts_with('[') {
        let colon_count = host.matches(':').count();
        if colon_count == 1 {
            if let Some(colon) = host.rfind(':') {
                if let Ok(parsed_port) = host[(colon + 1)..].parse::<u16>() {
                    host = host[..colon].to_string();
                    port = port.or(Some(parsed_port));
                }
            }
        }
    }

    Ok((host, user, port))
}

pub fn find_ssh_executable() -> PathBuf {
    find_known_windows_ssh_executable().unwrap_or_else(|| {
        PathBuf::from(if cfg!(target_os = "windows") { "ssh.exe" } else { "ssh" })
    })
}

fn find_known_windows_ssh_executable() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        for env_name in ["WINDIR", "SystemRoot"] {
            if let Some(windir) = std::env::var_os(env_name) {
                let windir = PathBuf::from(windir);
                for candidate in [
                    windir.join("System32").join("OpenSSH").join("ssh.exe"),
                    windir.join("Sysnative").join("OpenSSH").join("ssh.exe"),
                ] {
                    if candidate.is_file() {
                        return Some(candidate);
                    }
                }
            }
        }
    }

    None
}

pub fn ssh_status_fast() -> SshInfo {
    if let Some(path) = find_known_windows_ssh_executable() {
        return SshInfo {
            found: true,
            path: path.display().to_string(),
            version: "可用".into(),
            message: "已在 Windows OpenSSH 默认位置找到 ssh.exe。".into(),
        };
    }

    SshInfo {
        found: true,
        path: if cfg!(target_os = "windows") { "ssh.exe" } else { "ssh" }.into(),
        version: "未验证".into(),
        message: "未做耗时版本探测；启动 tunnel 时会由系统解析 ssh.exe，若不可用会显示具体错误。".into(),
    }
}

pub fn check_ssh() -> SshInfo {
    ssh_status_fast()
}

fn spawn_output_reader<R: Read + Send + 'static>(
    stream: R,
    is_error: bool,
    manager: Arc<TunnelManager>,
    managed: Arc<Mutex<ManagedTunnel>>,
    app: AppHandle,
) {
    thread::spawn(move || {
        let reader = BufReader::new(stream);
        for line in reader.lines().map_while(Result::ok) {
            if line.trim().is_empty() {
                continue;
            }
            let name = managed
                .lock()
                .map(|tunnel| tunnel.config.name.clone())
                .unwrap_or_else(|_| "tunnel".to_string());

            if is_error {
                remember_error(&managed, &line);
                emit_runtime(&app, &managed);
            }
            manager.push_log(&app, format!("[{name}] {line}"));
        }
    });
}

fn wait_for_startup(child: &mut Child, managed: &Arc<Mutex<ManagedTunnel>>) -> Result<(), String> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(1100) {
        if is_stop_requested(managed) {
            return Err("启动已取消。".into());
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                thread::sleep(Duration::from_millis(120));
                return Err(format!("ssh.exe 已退出，状态：{}。", status));
            }
            Ok(None) => thread::sleep(Duration::from_millis(100)),
            Err(err) => return Err(format!("检查 ssh.exe 状态失败：{}。", err)),
        }
    }
    Ok(())
}

fn set_state(app: &AppHandle, managed: &Arc<Mutex<ManagedTunnel>>, state: &str, message: &str) {
    if let Ok(mut tunnel) = managed.lock() {
        tunnel.state = state.to_string();
        if !message.trim().is_empty() {
            tunnel.last_error = message.trim().to_string();
        }
    }
    emit_runtime(app, managed);
}

fn emit_runtime(app: &AppHandle, managed: &Arc<Mutex<ManagedTunnel>>) {
    if let Ok(tunnel) = managed.lock() {
        let _ = app.emit("runtime-changed", tunnel.snapshot());
    }
}

fn remember_error(managed: &Arc<Mutex<ManagedTunnel>>, line: &str) {
    if let Ok(mut tunnel) = managed.lock() {
        tunnel.recent_errors.push_back(line.to_string());
        while tunnel.recent_errors.len() > 6 {
            tunnel.recent_errors.pop_front();
        }
        tunnel.last_error = tunnel
            .recent_errors
            .iter()
            .cloned()
            .collect::<Vec<_>>()
            .join("\n");
    }
}

fn effective_error(managed: &Arc<Mutex<ManagedTunnel>>, fallback: &str) -> String {
    managed
        .lock()
        .ok()
        .map(|tunnel| tunnel.last_error.trim().to_string())
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| fallback.to_string())
}

fn is_stop_requested(managed: &Arc<Mutex<ManagedTunnel>>) -> bool {
    managed
        .lock()
        .map(|tunnel| tunnel.stop_requested)
        .unwrap_or(true)
}

fn is_active(state: &str) -> bool {
    matches!(state, STATE_STARTING | STATE_RUNNING | STATE_RECONNECTING | STATE_STOPPING)
}

fn kill_process_tree(pid: u32) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let pid_text = pid.to_string();
        let status = Command::new("taskkill.exe")
            .args(["/PID", &pid_text, "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|err| format!("无法调用 taskkill：{err}"))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("taskkill 失败：{}", status))
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let pid_text = pid.to_string();
        let status = Command::new("kill")
            .args(["-TERM", &pid_text])
            .status()
            .map_err(|err| format!("无法调用 kill：{err}"))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("kill 失败：{}", status))
        }
    }
}

fn lock_error<T>(_: std::sync::PoisonError<T>) -> String {
    "内部状态锁定失败。".into()
}
