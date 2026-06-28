# Tunnel Tray

Tunnel Tray 是一个轻量的 SSH tunnel 托盘管理器，基于 **Tauri 2 + Rust 后端 + React/TypeScript 前端** 构建，实际 tunnel 由系统 OpenSSH Client `ssh.exe` 执行。

## 功能

- 管理 local forwarding：`ssh -L`
- 管理 dynamic SOCKS forwarding：`ssh -D`
- 管理 remote forwarding：`ssh -R`
- 直接调用 Windows OpenSSH Client，不内置 SSH 协议实现
- 支持系统托盘：显示、全部打开、全部关闭、编辑配置、打开配置目录、退出
- 支持 `.tunnel-tray.toml` 配置文件
- 支持配置文件外部修改后自动重新载入
- 支持异常退出后最多 5 次自动重连
- 浅色、极简、现代扁平界面
- 自定义 Tauri 窗口栏，保留拖拽、最小化、最大化/还原、关闭

## 配置路径

配置查找顺序：

```text
TUNNEL_TRAY_CONFIG
程序目录 .tunnel-tray.toml
%USERPROFILE%\.tunnel-tray.toml
```

示例见：

```text
examples/tunnel-tray.toml
```

## 配置格式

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

模式说明：

| mode | SSH 参数 | 用途 |
| --- | --- | --- |
| `local` | `-L` | 本地端口转发 |
| `socks` | `-D` | 本地 SOCKS 代理 |
| `remote` | `-R` | 远程端口转发 |
| `socks-remote` | `-R` | 远程 SOCKS，取决于远端 OpenSSH 支持 |

## Windows 开发环境

需要：

1. Node.js LTS 或当前稳定版
2. Rust stable，建议 MSVC toolchain
3. Visual Studio Build Tools / Visual Studio Installer 中的 **Desktop development with C++**
4. WebView2 Runtime，Windows 11 通常自带；较新的 Windows 10 通常也已具备
5. Windows OpenSSH Client：运行时需要 `ssh.exe`

检查 OpenSSH Client（可选）：

```powershell
ssh -V
```

应用启动时会快速检查 Windows OpenSSH 的默认位置。若默认位置未找到，应用仍会在启动 tunnel 时调用 `ssh.exe`，并由 Windows 按 PATH 解析。若缺失，可在 Windows "设置 → 系统 → 可选功能"里安装 **OpenSSH Client**。

## 开发运行

```powershell
npm install
npm run tauri dev
```

或：

```powershell
.\scripts\dev.ps1
```

## 构建

```powershell
npm install
npm run tauri build
```

或：

```powershell
.\scripts\build.ps1
```

构建产物通常在：

```text
src-tauri\target\release\bundle\nsis\
```

## GitHub Actions

已包含：

```text
.github/workflows/build.yml
.github/workflows/release.yml
```

- push / PR 会自动构建 Windows 版本并上传 workflow artifact。
- push tag，例如 `v0.1.0`，会自动创建 GitHub Release 并上传 Tauri 产物。

发布：

```powershell
git tag v0.1.0
git push origin v0.1.0
```
