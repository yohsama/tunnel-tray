# Tunnel Tray

Windows SSH 隧道托盘管理器。通过系统 OpenSSH Client 管理本地/远程端口转发和 SOCKS 代理，驻留系统托盘，轻量无侵入。

## 功能

- **本地转发** (`ssh -L`)、**远程转发** (`ssh -R`)、**SOCKS 代理** (`ssh -D`)
- 系统托盘常驻，一键开启/关闭所有隧道
- 支持 `.tunnel-tray.toml` 配置文件，外部修改自动热加载
- 异常断开后自动重连（最多 5 次）
- 浅色扁平界面，自定义窗口标题栏

## 安装

从 [Releases](../../releases) 下载最新 `tunnel-tray.exe`。

> 需要 Windows 10+ 及 OpenSSH Client。若未安装，在 "设置 → 系统 → 可选功能" 中添加。

## 配置

配置文件按以下顺序查找（取首个匹配）：

1. 环境变量 `TUNNEL_TRAY_CONFIG` 指定的路径
2. 程序同目录下的 `.tunnel-tray.toml`
3. `%USERPROFILE%\.tunnel-tray.toml`

完整示例见 [`examples/tunnel-tray.toml`](examples/tunnel-tray.toml)。

### 配置格式

```toml
[[tunnels]]
name = "local-web"
local = "8080"
remote = "127.0.0.1:80"
mode = "local"
host = "my-server"
user = "deploy"
port = 22
identity = "~/.ssh/id_ed25519"
group = "default"
keep_alive = 120
```

### 转发模式

| mode | SSH 参数 | 说明 |
| --- | --- | --- |
| `local` | `-L` | 本地端口转发 |
| `socks` | `-D` | 本地 SOCKS 代理 |
| `remote` | `-R` | 远程端口转发 |
| `socks-remote` | `-R` | 远程 SOCKS（需远端 OpenSSH 支持） |

## 开发

### 环境要求

- Node.js LTS
- Rust stable（MSVC toolchain）
- Visual Studio Build Tools（**Desktop development with C++** 组件）
- WebView2 Runtime（Windows 11 内置，Windows 10 较新版本已包含）

### 运行

```powershell
npm install
npm run tauri dev
```

### 构建

```powershell
npm install
npm run tauri build
```

编译输出 `src-tauri\target\release\tunnel-tray.exe`。

## 技术栈

Tauri 2 · Rust · React · TypeScript · Windows OpenSSH Client

## 许可

MIT
