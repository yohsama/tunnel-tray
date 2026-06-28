export type TunnelMode = "local" | "socks" | "remote" | "socks-remote";
export type RuntimeState = "closed" | "starting" | "running" | "stopping" | "reconnecting" | "failed";

export interface TunnelConfig {
  name: string;
  local: string;
  remote: string;
  mode: TunnelMode;
  host: string;
  user: string;
  port: number;
  identity: string;
  group: string;
  keep_alive: number;
}

export interface AppConfig {
  tunnels: TunnelConfig[];
}

export interface RuntimeSnapshot {
  name: string;
  state: RuntimeState;
  process_id?: number | null;
  started_at?: string | null;
  last_error: string;
}

export interface LogEntry {
  timestamp: string;
  message: string;
}

export interface SshInfo {
  found: boolean;
  path: string;
  version: string;
  message: string;
}

export interface AppStateResponse {
  config_path: string;
  config: AppConfig;
  runtime: RuntimeSnapshot[];
  logs: LogEntry[];
  ssh: SshInfo;
}
