import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  AppConfig,
  AppStateResponse,
  LogEntry,
  RuntimeSnapshot,
  RuntimeState,
  SshInfo,
  TunnelConfig,
  TunnelMode,
} from "./types";

const emptyTunnel = (): TunnelConfig => ({
  name: "",
  local: "8080",
  remote: "127.0.0.1:80",
  mode: "local",
  host: "",
  user: "",
  port: 0,
  identity: "",
  group: "",
  keep_alive: 120,
});

const modeLabels: Record<TunnelMode, string> = {
  local: "Local",
  socks: "SOCKS",
  remote: "Remote",
  "socks-remote": "Remote SOCKS",
};

const activeStates: RuntimeState[] = ["starting", "running", "reconnecting", "stopping"];

function App() {
  const [configPath, setConfigPath] = useState("");
  const [config, setConfig] = useState<AppConfig>({ tunnels: [] });
  const [runtime, setRuntime] = useState<RuntimeSnapshot[]>([]);
  const [logs, setLogs] = useState<LogEntry[]>([]);
  const [ssh, setSsh] = useState<SshInfo | null>(null);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [toast, setToast] = useState<string | null>(null);
  const [editing, setEditing] = useState<{ tunnel: TunnelConfig; index: number | null } | null>(null);

  const showToast = useCallback((message: string) => {
    setToast(message);
    window.setTimeout(() => setToast(null), 2600);
  }, []);

  const loadState = useCallback(async () => {
    const state = await invoke<AppStateResponse>("get_app_state");
    setConfigPath(state.config_path);
    setConfig(state.config);
    setRuntime(state.runtime);
    setLogs(state.logs);
    setSsh(state.ssh);
    setLoading(false);
  }, []);

  useEffect(() => {
    loadState().catch((error) => {
      setLoading(false);
      showToast(String(error));
    });

    const unlisteners: Array<() => void> = [];
    listen<RuntimeSnapshot>("runtime-changed", (event) => {
      setRuntime((current) => upsertRuntime(current, event.payload));
    }).then((unlisten) => unlisteners.push(unlisten));

    listen<LogEntry>("log-entry", (event) => {
      setLogs((current) => [...current.slice(-299), event.payload]);
    }).then((unlisten) => unlisteners.push(unlisten));

    listen<AppConfig>("config-changed", (event) => {
      setConfig(event.payload);
      showToast("配置文件已重新载入");
    }).then((unlisten) => unlisteners.push(unlisten));

    return () => {
      unlisteners.forEach((unlisten) => unlisten());
    };
  }, [loadState, showToast]);

  const runtimeByName = useMemo(() => {
    return new Map(runtime.map((item) => [item.name, item]));
  }, [runtime]);

  const filteredTunnels = useMemo(() => {
    const text = query.trim().toLowerCase();
    if (!text) return config.tunnels;
    return config.tunnels.filter((tunnel) => {
      return [tunnel.name, tunnel.group, tunnel.mode, tunnel.local, tunnel.remote, tunnel.host, tunnel.user]
        .filter(Boolean)
        .some((value) => value.toLowerCase().includes(text));
    });
  }, [config.tunnels, query]);

  const activeCount = useMemo(() => {
    return runtime.filter((item) => activeStates.includes(item.state)).length;
  }, [runtime]);

  async function runAction(label: string, action: () => Promise<unknown>, success?: string) {
    setBusy(label);
    try {
      await action();
      await loadState();
      if (success) showToast(success);
    } catch (error) {
      showToast(String(error));
    } finally {
      setBusy(null);
    }
  }

  function addTunnel() {
    setEditing({ tunnel: emptyTunnel(), index: null });
  }

  function editTunnel(tunnel: TunnelConfig) {
    const index = config.tunnels.findIndex((item) => item.name === tunnel.name);
    setEditing({ tunnel: { ...tunnel }, index });
  }

  async function saveTunnel(nextTunnel: TunnelConfig, index: number | null) {
    const normalized = normalizeTunnel(nextTunnel);
    const next: AppConfig = {
      tunnels: index === null
        ? [...config.tunnels, normalized]
        : config.tunnels.map((item, itemIndex) => (itemIndex === index ? normalized : item)),
    };
    await runAction(
      "save",
      async () => {
        const saved = await invoke<AppConfig>("save_config", { config: next });
        setConfig(saved);
        setEditing(null);
      },
      "配置已保存",
    );
  }

  async function deleteTunnel(tunnel: TunnelConfig) {
    const confirmed = window.confirm(`删除 ${tunnel.name}？运行中的 tunnel 会被停止。`);
    if (!confirmed) return;
    const next: AppConfig = {
      tunnels: config.tunnels.filter((item) => item.name !== tunnel.name),
    };
    await runAction(
      "delete",
      async () => {
        const saved = await invoke<AppConfig>("save_config", { config: next });
        setConfig(saved);
      },
      "已删除",
    );
  }

  return (
    <div className="window-frame">
      <WindowTitlebar activeCount={activeCount} />
      <main className="app-shell">
      <section className="topbar">
        <div>
          <div className="eyebrow">SSH tunnel manager</div>
          <h1>Tunnel Tray</h1>
        </div>
        <div className="topbar-actions">
          <button className="button secondary" onClick={() => runAction("reload", () => invoke("reload_config"), "配置已刷新")} disabled={loading || !!busy}>
            刷新
          </button>
          <button className="button secondary" onClick={() => runAction("open-config", () => invoke("open_config_file"))} disabled={loading || !!busy}>
            编辑配置
          </button>
          <button className="button secondary" onClick={() => runAction("open-dir", () => invoke("open_config_dir"))} disabled={loading || !!busy}>
            配置目录
          </button>
          <button className="button primary" onClick={addTunnel} disabled={loading || !!busy}>
            新增 Tunnel
          </button>
        </div>
      </section>

      <section className="summary-grid">
        <InfoCard label="配置文件" value={loading ? "正在载入..." : configPath || "未创建"} wide />
        <InfoCard label="总数" value={String(config.tunnels.length)} />
        <InfoCard label="运行中" value={String(activeCount)} />
        <InfoCard label="SSH Client" value={ssh?.found ? ssh.version || "Detected" : "Missing"} tone={ssh?.found ? "ok" : "danger"} />
      </section>

      {loading && (
        <section className="notice loading-inline">
          <div className="spinner small" />
          <span>正在载入配置和运行状态...</span>
        </section>
      )}

      {ssh && !ssh.found && (
        <section className="notice danger">
          <strong>未检测到 Windows OpenSSH Client。</strong>
          <span>{ssh.message}</span>
          <code>设置 → 系统 → 可选功能 → 添加 OpenSSH Client</code>
        </section>
      )}

      <section className="toolbar-card">
        <div className="searchbox">
          <span>搜索</span>
          <input value={query} onChange={(event) => setQuery(event.target.value)} placeholder="名称、分组、主机、端口" />
        </div>
        <div className="toolbar-actions">
          <button className="button secondary" onClick={() => runAction("start-all", () => invoke("start_all"), "已执行全部打开")} disabled={loading || !!busy}>
            全部打开
          </button>
          <button className="button secondary" onClick={() => runAction("stop-all", () => invoke("stop_all"), "已执行全部关闭")} disabled={loading || !!busy}>
            全部关闭
          </button>
        </div>
      </section>

      <section className="table-card">
        <table>
          <thead>
            <tr>
              <th className="col-state">状态</th>
              <th>名称</th>
              <th>模式</th>
              <th>监听</th>
              <th>目标</th>
              <th>SSH 主机</th>
              <th>分组</th>
              <th className="col-actions">操作</th>
            </tr>
          </thead>
          <tbody>
            {loading ? (
              <tr>
                <td colSpan={8} className="empty-cell">正在载入 tunnel 配置...</td>
              </tr>
            ) : filteredTunnels.length === 0 && (
              <tr>
                <td colSpan={8} className="empty-cell">没有匹配的 tunnel。</td>
              </tr>
            )}
            {filteredTunnels.map((tunnel) => {
              const state = runtimeByName.get(tunnel.name);
              const active = state ? activeStates.includes(state.state) : false;
              return (
                <tr key={tunnel.name || tunnel.local}>
                  <td>
                    <StatusPill state={state?.state || "closed"} />
                  </td>
                  <td>
                    <div className="name-cell">
                      <strong>{tunnel.name || "未命名"}</strong>
                      {state?.process_id && <span>PID {state.process_id}</span>}
                    </div>
                  </td>
                  <td>{modeLabels[tunnel.mode] || tunnel.mode}</td>
                  <td><code>{tunnel.local}</code></td>
                  <td>{tunnel.mode.includes("socks") ? <span className="muted">SOCKS</span> : <code>{tunnel.remote}</code>}</td>
                  <td>
                    <div className="host-cell">
                      <span>{formatHost(tunnel)}</span>
                      {tunnel.identity && <small>{tunnel.identity}</small>}
                    </div>
                  </td>
                  <td>{tunnel.group || <span className="muted">-</span>}</td>
                  <td>
                    <div className="row-actions">
                      <button className="text-button" onClick={() => editTunnel(tunnel)}>设置</button>
                      {active ? (
                        <button className="text-button danger" onClick={() => runAction(`stop-${tunnel.name}`, () => invoke("stop_tunnel", { name: tunnel.name }), "已关闭")}>
                          关闭
                        </button>
                      ) : (
                        <button className="text-button" onClick={() => runAction(`start-${tunnel.name}`, () => invoke("start_tunnel", { name: tunnel.name }), "已打开")}>
                          打开
                        </button>
                      )}
                      <button className="text-button muted-action" onClick={() => deleteTunnel(tunnel)}>删除</button>
                    </div>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </section>

      <section className="log-card">
        <div className="section-title">
          <h2>日志</h2>
          <button className="text-button" onClick={() => setLogs([])}>清空显示</button>
        </div>
        <div className="logs">
          {logs.length === 0 ? (
            <span className="muted">暂无日志。</span>
          ) : logs.slice(-80).map((entry, index) => (
            <div className="log-line" key={`${entry.timestamp}-${index}`}>
              <time>{entry.timestamp}</time>
              <span>{entry.message}</span>
            </div>
          ))}
        </div>
      </section>

      {editing && (
        <TunnelEditor
          value={editing.tunnel}
          index={editing.index}
          onCancel={() => setEditing(null)}
          onSave={saveTunnel}
        />
      )}

      {toast && <div className="toast">{toast}</div>}
      </main>
    </div>
  );
}

function WindowTitlebar({
  activeCount,
}: {
  activeCount: number;
}) {
  const minRef = useRef<HTMLButtonElement>(null);
  const maxRef = useRef<HTMLButtonElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);
  const dragRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const minEl = minRef.current;
    const maxEl = maxRef.current;
    const closeEl = closeRef.current;
    const dragEl = dragRef.current;

    if (!minEl || !maxEl || !closeEl) return;

    const onMin = (e: MouseEvent) => { e.stopPropagation(); invoke("minimize_window"); };
    const onMax = (e: MouseEvent) => { e.stopPropagation(); invoke("toggle_maximize_window"); };
    const onClose = (e: MouseEvent) => { e.stopPropagation(); invoke("close_window"); };
    const onDbl = () => { invoke("toggle_maximize_window"); };

    minEl.addEventListener("mousedown", onMin);
    maxEl.addEventListener("mousedown", onMax);
    closeEl.addEventListener("mousedown", onClose);
    dragEl?.addEventListener("dblclick", onDbl);

    return () => {
      minEl.removeEventListener("mousedown", onMin);
      maxEl.removeEventListener("mousedown", onMax);
      closeEl.removeEventListener("mousedown", onClose);
      dragEl?.removeEventListener("dblclick", onDbl);
    };
  }, []);

  return (
    <header className="app-titlebar">
      <div className="titlebar-drag-area" data-tauri-drag-region ref={dragRef}>
        <div className="titlebar-brand">
          <div className="titlebar-mark" aria-hidden="true">T</div>
          <div className="titlebar-text">
            <strong>Tunnel Tray</strong>
            <span>{activeCount} active</span>
          </div>
        </div>
      </div>
      <div className="titlebar-controls">
        <button className="titlebar-button" type="button" ref={minRef} aria-label="最小化">
          <span aria-hidden="true">−</span>
        </button>
        <button className="titlebar-button" type="button" ref={maxRef} aria-label="最大化或还原">
          <span aria-hidden="true">□</span>
        </button>
        <button className="titlebar-button close" type="button" ref={closeRef} aria-label="关闭">
          <span aria-hidden="true">×</span>
        </button>
      </div>
    </header>
  );
}

function TunnelEditor({
  value,
  index,
  onCancel,
  onSave,
}: {
  value: TunnelConfig;
  index: number | null;
  onCancel: () => void;
  onSave: (value: TunnelConfig, index: number | null) => Promise<void>;
}) {
  const [draft, setDraft] = useState<TunnelConfig>(value);
  const mode = draft.mode;

  function update<Key extends keyof TunnelConfig>(key: Key, next: TunnelConfig[Key]) {
    setDraft((current) => ({ ...current, [key]: next }));
  }

  return (
    <div className="sheet-backdrop" onMouseDown={(event) => event.target === event.currentTarget && onCancel()}>
      <aside className="sheet" aria-label="Tunnel settings">
        <div className="sheet-header">
          <div>
            <div className="eyebrow">Tunnel settings</div>
            <h2>{index === null ? "新增 Tunnel" : "编辑 Tunnel"}</h2>
          </div>
          <button className="icon-button" onClick={onCancel} aria-label="关闭">×</button>
        </div>

        <div className="form-grid">
          <Field label="名称">
            <input value={draft.name} onChange={(event) => update("name", event.target.value)} placeholder="prod-db" autoFocus />
          </Field>
          <Field label="模式">
            <select value={draft.mode} onChange={(event) => update("mode", event.target.value as TunnelMode)}>
              <option value="local">Local (-L)</option>
              <option value="socks">SOCKS (-D)</option>
              <option value="remote">Remote (-R)</option>
              <option value="socks-remote">Remote SOCKS (-R)</option>
            </select>
          </Field>
          <Field label={mode === "remote" || mode === "socks-remote" ? "远端监听" : "本地监听"} hint="只填端口时默认绑定 127.0.0.1">
            <input value={draft.local} onChange={(event) => update("local", event.target.value)} placeholder="8080 或 127.0.0.1:8080" />
          </Field>
          {!mode.includes("socks") && (
            <Field label="转发目标" hint="例如 127.0.0.1:5432">
              <input value={draft.remote} onChange={(event) => update("remote", event.target.value)} placeholder="127.0.0.1:80" />
            </Field>
          )}
          <Field label="SSH 主机" hint="支持别名、host、user@host、host:port">
            <input value={draft.host} onChange={(event) => update("host", event.target.value)} placeholder="server-alias 或 example.com" />
          </Field>
          <Field label="SSH 用户">
            <input value={draft.user} onChange={(event) => update("user", event.target.value)} placeholder="留空则使用 ssh config" />
          </Field>
          <Field label="SSH 端口">
            <input
              type="number"
              min="0"
              max="65535"
              value={draft.port || ""}
              onChange={(event) => update("port", numberValue(event.target.value))}
              placeholder="留空"
            />
          </Field>
          <Field label="私钥路径">
            <input value={draft.identity} onChange={(event) => update("identity", event.target.value)} placeholder="~/.ssh/id_ed25519" />
          </Field>
          <Field label="分组">
            <input value={draft.group} onChange={(event) => update("group", event.target.value)} placeholder="default" />
          </Field>
          <Field label="Keep-alive 秒数">
            <input
              type="number"
              min="5"
              value={draft.keep_alive}
              onChange={(event) => update("keep_alive", numberValue(event.target.value) || 120)}
            />
          </Field>
        </div>

        <div className="sheet-footer">
          <button className="button secondary" onClick={onCancel}>取消</button>
          <button className="button primary" onClick={() => onSave(draft, index)}>保存</button>
        </div>
      </aside>
    </div>
  );
}

function Field({ label, hint, children }: { label: string; hint?: string; children: React.ReactNode }) {
  return (
    <label className="field">
      <span>{label}</span>
      {children}
      {hint && <small>{hint}</small>}
    </label>
  );
}

function InfoCard({ label, value, wide, tone }: { label: string; value: string; wide?: boolean; tone?: "ok" | "danger" }) {
  return (
    <article className={`info-card ${wide ? "wide" : ""} ${tone || ""}`}>
      <span>{label}</span>
      <strong title={value}>{value}</strong>
    </article>
  );
}

function StatusPill({ state }: { state: RuntimeState }) {
  const label: Record<RuntimeState, string> = {
    closed: "Closed",
    starting: "Starting",
    running: "Running",
    stopping: "Stopping",
    reconnecting: "Reconnect",
    failed: "Failed",
  };
  return <span className={`status-pill ${state}`}>{label[state] || state}</span>;
}

function upsertRuntime(current: RuntimeSnapshot[], next: RuntimeSnapshot) {
  const exists = current.some((item) => item.name === next.name);
  if (!exists) return [...current, next];
  return current.map((item) => (item.name === next.name ? next : item));
}

function normalizeTunnel(tunnel: TunnelConfig): TunnelConfig {
  return {
    ...tunnel,
    name: tunnel.name.trim(),
    local: tunnel.local.trim(),
    remote: tunnel.remote.trim(),
    host: tunnel.host.trim(),
    user: tunnel.user.trim(),
    identity: tunnel.identity.trim(),
    group: tunnel.group.trim(),
    port: tunnel.port || 0,
    keep_alive: tunnel.keep_alive || 120,
  };
}

function numberValue(value: string) {
  const parsed = Number.parseInt(value, 10);
  return Number.isFinite(parsed) ? parsed : 0;
}

function formatHost(tunnel: TunnelConfig) {
  const user = tunnel.user ? `${tunnel.user}@` : "";
  const port = tunnel.port ? `:${tunnel.port}` : "";
  return `${user}${tunnel.host}${port}`;
}

export default App;
