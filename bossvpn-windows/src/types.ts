export type JewelFamily = "teal" | "violet" | "plum" | "navy" | "amber";
export type RouteMode = "local" | "vpn";
export type DaemonStatus =
  | "LOCAL_READY"
  | "CONNECTING"
  | "VPN_READY"
  | "RECONNECTING"
  | "DISCONNECTING"
  | "DEGRADED";

export type QuickLinkVisibility = "always" | "vpn-only" | "local-only";

export interface QuickLink {
  id: string;
  name: string;
  visibility: QuickLinkVisibility;
  localUrl: string;
  vpnUrl?: string | null;
  family: JewelFamily | string;
  icon: string;
  note: string;
}

export interface EndpointVar {
  id: string;
  name: string;
  host: string;
  note: string;
}

export interface RemoteOverride {
  host: string;
  port: number;
  proto: string;
}

export interface VpnRouteEntry {
  cidr: string;
  note: string;
  enabled: boolean;
}

export interface VpnProfile {
  id: string;
  name: string;
  kind: "openvpn-cli" | "wireguard" | "easytier";
  ovpnPath: string;
  username: string;
  keychainService: string;
  openvpnBinary: string;
  remoteOverride?: RemoteOverride | null;
  keepOvpnRoutes: boolean;
  customRoutes: VpnRouteEntry[];
}

export interface ProxyConfig {
  httpListen: string;
  httpsListen: string;
  enableLocalTls: boolean;
  vipPrefix: string;
}

export interface HttpRouteTarget {
  upstream: string;
  pathPrefix: string;
  overrideHost?: string | null;
  stripResponseHeaders: string[];
}

export interface ServiceRule {
  id: string;
  name: string;
  enabled: boolean;
  domains: string[];
  tlsDomains: string[];
  openUrl?: string | null;
  local: HttpRouteTarget;
  vpn: HttpRouteTarget;
}

export type HostAliasMode = "direct-hosts" | "tcp-proxy";

export interface HostAlias {
  id: string;
  name: string;
  domain: string;
  enabled: boolean;
  mode: HostAliasMode;
  localHost?: string | null;
  vpnHost?: string | null;
  vip?: string | null;
  listenPort?: number | null;
  localTarget?: string | null;
  vpnTarget?: string | null;
  note: string;
}

export interface AppConfig {
  schemaVersion: number;
  proxy: ProxyConfig;
  endpoints: EndpointVar[];
  vpn: {
    activeProfileId: string;
    connectTimeoutSeconds: number;
    disconnectTimeoutSeconds: number;
    profiles: VpnProfile[];
  };
  services: ServiceRule[];
  hostAliases: HostAlias[];
  quickLinks?: QuickLink[];
}

export interface UncoveredTarget {
  ip: string;
  sourceLabel: string;
  suggestedCidr24: string;
  suggestedCidr32: string;
}

export interface RuntimeSnapshot {
  status: DaemonStatus;
  activeRoute: RouteMode;
  activeProfileId?: string | null;
  tunnelIp?: string | null;
  utunInterface?: string | null;
  connectedSinceEpoch?: number | null;
  bytesIn: number;
  bytesOut: number;
  rateInBps: number;
  rateOutBps: number;
  lastError?: string | null;
  ovpnRoutes: string[];
  effectiveVpnRoutes: string[];
  uncoveredTargets: UncoveredTarget[];
  proxyHttpListening: boolean;
  proxyHttpsListening: boolean;
  tcpListeners: number;
  hostsSynced: boolean;
  daemonVersion: string;
}

export interface LogEntry {
  source: "daemon" | "openvpn" | "proxy" | "hosts";
  level: "debug" | "info" | "warn" | "error";
  ts: string;
  line: string;
}

export interface DoctorCheck {
  id: string;
  title: string;
  status: "pass" | "warn" | "fail";
  detail: string;
  fixHint?: string | null;
}

export interface DoctorReport {
  generatedAt: string;
  checks: DoctorCheck[];
}

export interface TrafficPayload {
  bytesIn: number;
  bytesOut: number;
  rateInBps: number;
  rateOutBps: number;
}

export type MainTab = "overview" | "routes" | "services" | "logs" | "doctor";
export type ServicesSubTab = "endpoints" | "http" | "aliases";

export const OFFLINE_SNAPSHOT: RuntimeSnapshot = {
  status: "DEGRADED",
  activeRoute: "local",
  bytesIn: 0,
  bytesOut: 0,
  rateInBps: 0,
  rateOutBps: 0,
  lastError: "守护服务未安装或未启动",
  ovpnRoutes: [],
  effectiveVpnRoutes: [],
  uncoveredTargets: [],
  proxyHttpListening: false,
  proxyHttpsListening: false,
  tcpListeners: 0,
  hostsSynced: false,
  daemonVersion: "-",
};

export const EMPTY_CONFIG: AppConfig = {
  schemaVersion: 2,
  proxy: {
    httpListen: "127.0.0.1:80",
    httpsListen: "127.0.0.1:443",
    enableLocalTls: true,
    vipPrefix: "127.0.10",
  },
  endpoints: [],
  vpn: {
    activeProfileId: "company-ovpn",
    connectTimeoutSeconds: 45,
    disconnectTimeoutSeconds: 20,
    profiles: [],
  },
  services: [],
  hostAliases: [],
  quickLinks: [],
};

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

export function formatRate(bps: number): string {
  return `${formatBytes(bps)}/s`;
}

export function expandTemplate(input: string, endpoints: EndpointVar[]): string {
  let out = input;
  for (const ep of endpoints) {
    out = out.split(`\${${ep.id}}`).join(ep.host);
  }
  return out;
}

export function activeProfile(cfg: AppConfig): VpnProfile | undefined {
  return cfg.vpn.profiles.find((p) => p.id === cfg.vpn.activeProfileId);
}

export function effectiveQuickLinks(cfg: AppConfig): QuickLink[] {
  if (cfg.quickLinks && cfg.quickLinks.length > 0) {
    return cfg.quickLinks;
  }
  return cfg.services
    .filter((s) => s.enabled && s.openUrl)
    .map((s, idx) => ({
      id: s.id,
      name: s.name,
      visibility: "always" as QuickLinkVisibility,
      localUrl: s.openUrl!,
      vpnUrl: null,
      family: idx % 2 === 0 ? "violet" : "navy",
      icon: s.id === "nexus" ? "cube.box" : "arrow.up.right",
      note: "",
    }));
}

export function visibleQuickLinks(
  cfg: AppConfig,
  mode: RouteMode,
  includeAll = false
): QuickLink[] {
  const all = effectiveQuickLinks(cfg);
  if (includeAll) return all;
  return all.filter((link) => {
    if (link.visibility === "always") return true;
    if (link.visibility === "vpn-only") return mode === "vpn";
    return mode === "local";
  });
}

export function resolveQuickLinkUrl(
  link: QuickLink,
  cfg: AppConfig,
  mode: RouteMode
): string {
  const raw = mode === "vpn" && link.vpnUrl && link.vpnUrl.trim() ? link.vpnUrl : link.localUrl;
  return expandTemplate(raw.trim(), cfg.endpoints);
}

export function nextAvailableVip(cfg: AppConfig): string {
  const used = new Set(cfg.hostAliases.map((a) => a.vip).filter(Boolean));
  for (let i = 1; i <= 254; i++) {
    const candidate = `${cfg.proxy.vipPrefix}.${i}`;
    if (!used.has(candidate)) return candidate;
  }
  return `${cfg.proxy.vipPrefix}.1`;
}

export function hostsPreview(cfg: AppConfig, mode: RouteMode): string {
  const lines = ["# BEGIN BOSSVPN HOSTS"];
  for (const svc of cfg.services) {
    if (!svc.enabled) continue;
    for (const d of svc.domains) {
      lines.push(`127.0.0.1 ${d}`);
    }
  }
  for (const alias of cfg.hostAliases) {
    if (!alias.enabled) continue;
    if (alias.mode === "direct-hosts") {
      const raw = mode === "local" ? alias.localHost : alias.vpnHost || alias.localHost;
      if (raw) lines.push(`${expandTemplate(raw, cfg.endpoints)} ${alias.domain}`);
    } else if (alias.vip) {
      lines.push(`${alias.vip} ${alias.domain}`);
    }
  }
  lines.push("# END BOSSVPN HOSTS");
  return lines.join("\n");
}

export interface RulesBundle {
  bundleVersion: number;
  kind: string;
  exportedAt?: string | null;
  endpoints: EndpointVar[];
  services: ServiceRule[];
  hostAliases: HostAlias[];
  quickLinks: QuickLink[];
  customRoutes: VpnRouteEntry[];
}

export function exportRulesBundle(cfg: AppConfig): RulesBundle {
  const routes = activeProfile(cfg)?.customRoutes ?? [];
  return {
    bundleVersion: 1,
    kind: "bossvpn-rules",
    exportedAt: new Date().toISOString(),
    endpoints: cfg.endpoints ?? [],
    services: cfg.services ?? [],
    hostAliases: cfg.hostAliases ?? [],
    quickLinks: effectiveQuickLinks(cfg),
    customRoutes: routes,
  };
}

export function exportRulesJson(cfg: AppConfig): string {
  return JSON.stringify(exportRulesBundle(cfg), null, 2);
}

export function parseRulesBundle(rawJson: string): RulesBundle {
  const parsed = JSON.parse(rawJson) as Record<string, unknown>;
  if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
    throw new Error("规则文件必须是 JSON 对象");
  }
  if (parsed.kind === "bossvpn-rules" || !("vpn" in parsed)) {
    return {
      bundleVersion: typeof parsed.bundleVersion === "number" ? parsed.bundleVersion : 1,
      kind: "bossvpn-rules",
      exportedAt: typeof parsed.exportedAt === "string" ? parsed.exportedAt : null,
      endpoints: Array.isArray(parsed.endpoints) ? (parsed.endpoints as EndpointVar[]) : [],
      services: Array.isArray(parsed.services) ? (parsed.services as ServiceRule[]) : [],
      hostAliases: Array.isArray(parsed.hostAliases) ? (parsed.hostAliases as HostAlias[]) : [],
      quickLinks: Array.isArray(parsed.quickLinks) ? (parsed.quickLinks as QuickLink[]) : [],
      customRoutes: Array.isArray(parsed.customRoutes) ? (parsed.customRoutes as VpnRouteEntry[]) : [],
    };
  }
  return exportRulesBundle(parsed as unknown as AppConfig);
}

export function applyRulesBundle(
  cfg: AppConfig,
  bundle: RulesBundle,
  replaceExisting: boolean
): AppConfig {
  const updated = structuredClone(cfg);
  const prof = activeProfile(updated);
  if (replaceExisting) {
    updated.endpoints = structuredClone(bundle.endpoints);
    updated.services = structuredClone(bundle.services);
    updated.hostAliases = structuredClone(bundle.hostAliases);
    updated.quickLinks = structuredClone(bundle.quickLinks);
    if (prof) {
      prof.customRoutes = structuredClone(bundle.customRoutes);
    }
  } else {
    for (const ep of bundle.endpoints) {
      const i = updated.endpoints.findIndex((x) => x.id === ep.id);
      if (i >= 0) updated.endpoints[i] = structuredClone(ep);
      else updated.endpoints.push(structuredClone(ep));
    }
    for (const svc of bundle.services) {
      const i = updated.services.findIndex((x) => x.id === svc.id);
      if (i >= 0) updated.services[i] = structuredClone(svc);
      else updated.services.push(structuredClone(svc));
    }
    for (const alias of bundle.hostAliases) {
      const i = updated.hostAliases.findIndex((x) => x.id === alias.id);
      if (i >= 0) updated.hostAliases[i] = structuredClone(alias);
      else updated.hostAliases.push(structuredClone(alias));
    }
    const links = updated.quickLinks && updated.quickLinks.length > 0
      ? structuredClone(updated.quickLinks)
      : effectiveQuickLinks(updated);
    for (const link of bundle.quickLinks) {
      const i = links.findIndex((x) => x.id === link.id);
      if (i >= 0) links[i] = structuredClone(link);
      else links.push(structuredClone(link));
    }
    updated.quickLinks = links;
    if (prof) {
      const routes = [...(prof.customRoutes ?? [])];
      for (const route of bundle.customRoutes) {
        if (!routes.some((r) => r.cidr === route.cidr)) {
          routes.push(structuredClone(route));
        }
      }
      prof.customRoutes = routes;
    }
  }
  return updated;
}
