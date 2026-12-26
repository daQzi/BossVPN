import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppConfig,
  DoctorReport,
  LogEntry,
  RuntimeSnapshot,
  TrafficPayload,
} from "./types";

export const api = {
  getState: () => invoke<RuntimeSnapshot>("get_state"),
  getConfig: () => invoke<AppConfig>("get_config"),
  saveConfig: (config: AppConfig) => invoke<RuntimeSnapshot>("save_config", { config }),
  connectVpn: (profileId?: string, username?: string) =>
    invoke<RuntimeSnapshot>("connect_vpn", {
      profileId: profileId ?? null,
      username: username ?? null,
    }),
  disconnectVpn: () => invoke<RuntimeSnapshot>("disconnect_vpn"),
  importOvpn: (profileId: string, name: string | null, content: string, username: string | null) =>
    invoke<RuntimeSnapshot>("import_ovpn", { profileId, name, content, username }),
  addVpnRoute: (profileId: string | null, cidr: string, note: string | null) =>
    invoke<RuntimeSnapshot>("add_vpn_route", { profileId, cidr, note }),
  runDoctor: () => invoke<DoctorReport>("run_doctor"),
  getFlClashRules: () => invoke<string>("get_flclash_rules"),
  getRecentLogs: (limit = 300) => invoke<LogEntry[]>("get_recent_logs", { limit }),
  hasSavedPassword: (service: string | null, profileId: string, username: string) =>
    invoke<boolean>("has_saved_password", { service, profileId, username }),
  saveCredentials: (
    service: string | null,
    profileId: string,
    username: string,
    password: string
  ) => invoke<void>("save_credentials", { service, profileId, username, password }),
  readTextFile: (path: string) => invoke<string>("read_text_file", { path }),
  writeTextFile: (path: string, content: string) => invoke<void>("write_text_file", { path, content }),
  openUrl: (url: string) => invoke<void>("open_url", { url }),
  openMavenSettings: () => invoke<string>("open_maven_settings"),
  installServiceUac: () => invoke<void>("install_service_uac"),

  onState: (cb: (snap: RuntimeSnapshot) => void): Promise<UnlistenFn> =>
    listen<RuntimeSnapshot>("daemon:state", (e) => cb(e.payload)),
  onOnline: (cb: (online: boolean) => void): Promise<UnlistenFn> =>
    listen<boolean>("daemon:online", (e) => cb(e.payload)),
  onTraffic: (cb: (t: TrafficPayload) => void): Promise<UnlistenFn> =>
    listen<TrafficPayload>("daemon:traffic", (e) => cb(e.payload)),
  onLog: (cb: (entry: LogEntry) => void): Promise<UnlistenFn> =>
    listen<LogEntry>("daemon:log", (e) => cb(e.payload)),
  onConfigReloaded: (cb: () => void): Promise<UnlistenFn> =>
    listen("daemon:config-reloaded", () => cb()),
  onTrayError: (cb: (msg: string) => void): Promise<UnlistenFn> =>
    listen<string>("tray:error", (e) => cb(e.payload)),
};
