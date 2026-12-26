import { useState } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";
import {
  ArrowLeftRight,
  ClipboardPaste,
  Copy,
  Download,
  FolderOpen,
  Globe,
  Lock,
  Network,
  Plus,
  Server,
  Trash2,
  Upload,
} from "lucide-react";
import { api } from "../api";
import {
  applyRulesBundle,
  exportRulesJson,
  hostsPreview,
  nextAvailableVip,
  parseRulesBundle,
  type AppConfig,
  type EndpointVar,
  type HostAlias,
  type HostAliasMode,
  type RulesBundle,
  type RuntimeSnapshot,
  type ServiceRule,
  type ServicesSubTab,
} from "../types";
import {
  JewelEmptyState,
  JewelListRow,
  JewelPlate,
  JewelSectionHeader,
  JewelSwitch,
  ModalSheet,
  SelectorChip,
} from "../components/JewelComponents";

export function ServicesView({
  online,
  snapshot,
  config,
  subTab,
  onSubTabChange,
  onSaveConfig,
  onToast,
}: {
  online: boolean;
  snapshot: RuntimeSnapshot;
  config: AppConfig;
  subTab: ServicesSubTab;
  onSubTabChange: (t: ServicesSubTab) => void;
  onSaveConfig: (cfg: AppConfig) => Promise<boolean>;
  onToast: (msg: string, isError?: boolean) => void;
}) {
  const [editingEndpoint, setEditingEndpoint] = useState<EndpointVar | null>(null);
  const [showEndpointModal, setShowEndpointModal] = useState(false);

  const [editingService, setEditingService] = useState<ServiceRule | null>(null);
  const [showServiceModal, setShowServiceModal] = useState(false);

  const [editingAlias, setEditingAlias] = useState<HostAlias | null>(null);
  const [showAliasModal, setShowAliasModal] = useState(false);

  const [showImportModal, setShowImportModal] = useState(false);
  const [showExportModal, setShowExportModal] = useState(false);

  const handleAdd = () => {
    if (subTab === "endpoints") {
      setEditingEndpoint(null);
      setShowEndpointModal(true);
    } else if (subTab === "http") {
      setEditingService(null);
      setShowServiceModal(true);
    } else {
      setEditingAlias(null);
      setShowAliasModal(true);
    }
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 20 }}>
      <div style={{ display: "flex", alignItems: "flex-end" }}>
        <div>
          <div className="jf-page-title">节点与域名</div>
          <div className="jf-body" style={{ marginTop: 4 }}>
            {config.endpoints.length} 个节点 · {config.services.length} 个服务 · {config.hostAliases.length} 个主机别名
          </div>
        </div>
        <div style={{ flex: 1 }} />
        <div style={{ display: "flex", gap: 8 }}>
          <SelectorChip
            title="导入规则"
            icon={<Download size={13} />}
            disabled={!online}
            onClick={() => setShowImportModal(true)}
          />
          <SelectorChip
            title="导出规则"
            icon={<Upload size={13} />}
            onClick={() => setShowExportModal(true)}
          />
          <SelectorChip title="新增" icon={<Plus size={13} />} selected onClick={handleAdd} />
        </div>
      </div>

      <div style={{ display: "flex", gap: 8 }}>
        <SelectorChip title="公共节点" selected={subTab === "endpoints"} onClick={() => onSubTabChange("endpoints")} />
        <SelectorChip title="HTTP/HTTPS 服务" selected={subTab === "http"} onClick={() => onSubTabChange("http")} />
        <SelectorChip title="内网主机域名" selected={subTab === "aliases"} onClick={() => onSubTabChange("aliases")} />
      </div>

      {subTab === "endpoints" && (
        <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
          <JewelSectionHeader family="teal" title="公共节点变量" countText="改一处全局热生效" />
          {config.endpoints.length === 0 ? (
            <JewelEmptyState title="暂无节点" subtitle="点击右上角新增如 ${vpn-gw} 的公共节点变量。" />
          ) : (
            <div>
              {config.endpoints.map((ep, idx) => (
                <JewelListRow
                  key={ep.id}
                  family="teal"
                  icon={<Network size={18} />}
                  title={ep.name}
                  subtitle={`\${${ep.id}}${ep.note ? ` · ${ep.note}` : ""}`}
                  showDivider={idx < config.endpoints.length - 1}
                  trailing={
                    <>
                      <span className="jf-mono jf-selectable" style={{ color: "var(--jf-secondary)" }}>
                        {ep.host}
                      </span>
                      <button
                        onClick={() => {
                          setEditingEndpoint(ep);
                          setShowEndpointModal(true);
                        }}
                        style={{ border: "none", background: "transparent", color: "var(--jf-ink)", fontSize: 12.5, fontWeight: 600, cursor: "pointer" }}
                      >
                        编辑
                      </button>
                      <button
                        onClick={() => {
                          const updated = structuredClone(config);
                          updated.endpoints = updated.endpoints.filter((x) => x.id !== ep.id);
                          onSaveConfig(updated);
                        }}
                        style={{ border: "none", background: "transparent", color: "var(--jf-tertiary)", cursor: "pointer" }}
                      >
                        <Trash2 size={16} />
                      </button>
                    </>
                  }
                />
              ))}
            </div>
          )}
        </div>
      )}

      {subTab === "http" && (
        <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
          <JewelSectionHeader family="violet" title="HTTP/HTTPS 服务" countText="直绑 127.0.0.1:80/443" />
          {config.services.length === 0 ? (
            <JewelEmptyState title="暂无服务" subtitle="新增服务后域名自动解析到本机并热切换本地 / VPN。" />
          ) : (
            <div>
              {config.services.map((svc, idx) => (
                <JewelListRow
                  key={svc.id}
                  family="violet"
                  icon={svc.tlsDomains.length > 0 ? <Lock size={17} /> : <Globe size={18} />}
                  title={svc.name + (svc.tlsDomains.length > 0 ? " · HTTPS" : "")}
                  subtitle={`${svc.domains.join(", ")}  →  ${svc.vpn.upstream}${svc.vpn.pathPrefix}`}
                  showDivider={idx < config.services.length - 1}
                  trailing={
                    <>
                      <JewelSwitch
                        checked={svc.enabled}
                        onChange={(val) => {
                          const updated = structuredClone(config);
                          if (updated.services[idx]) updated.services[idx].enabled = val;
                          onSaveConfig(updated);
                        }}
                      />
                      <button
                        onClick={() => {
                          setEditingService(svc);
                          setShowServiceModal(true);
                        }}
                        style={{ border: "none", background: "transparent", color: "var(--jf-ink)", fontSize: 12.5, fontWeight: 600, cursor: "pointer" }}
                      >
                        编辑
                      </button>
                      <button
                        onClick={() => {
                          const updated = structuredClone(config);
                          updated.services = updated.services.filter((x) => x.id !== svc.id);
                          onSaveConfig(updated);
                        }}
                        style={{ border: "none", background: "transparent", color: "var(--jf-tertiary)", cursor: "pointer" }}
                      >
                        <Trash2 size={16} />
                      </button>
                    </>
                  }
                />
              ))}
            </div>
          )}
        </div>
      )}

      {subTab === "aliases" && (
        <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
          <JewelSectionHeader family="plum" title="内网主机域名" countText="Hosts 直连 / TCP 转发" />
          {config.hostAliases.length === 0 ? (
            <JewelEmptyState title="暂无主机别名" subtitle="例如 mysql-dev.company.local，IP 更换时只需改一处。" />
          ) : (
            <div>
              {config.hostAliases.map((alias, idx) => (
                <JewelListRow
                  key={alias.id}
                  family="plum"
                  icon={alias.mode === "direct-hosts" ? <Server size={18} /> : <ArrowLeftRight size={18} />}
                  title={alias.domain}
                  subtitle={
                    alias.mode === "direct-hosts"
                      ? `Hosts · 本地 ${alias.localHost ?? "-"} · VPN ${alias.vpnHost ?? "-"}`
                      : `TCP ${alias.vip ?? "-"}:${alias.listenPort ?? 0} · 本地 ${alias.localTarget ?? "-"} · VPN ${alias.vpnTarget ?? "-"}`
                  }
                  showDivider={idx < config.hostAliases.length - 1}
                  trailing={
                    <>
                      <JewelSwitch
                        checked={alias.enabled}
                        onChange={(val) => {
                          const updated = structuredClone(config);
                          if (updated.hostAliases[idx]) updated.hostAliases[idx].enabled = val;
                          onSaveConfig(updated);
                        }}
                      />
                      <button
                        onClick={() => {
                          setEditingAlias(alias);
                          setShowAliasModal(true);
                        }}
                        style={{ border: "none", background: "transparent", color: "var(--jf-ink)", fontSize: 12.5, fontWeight: 600, cursor: "pointer" }}
                      >
                        编辑
                      </button>
                      <button
                        onClick={() => {
                          const updated = structuredClone(config);
                          updated.hostAliases = updated.hostAliases.filter((x) => x.id !== alias.id);
                          onSaveConfig(updated);
                        }}
                        style={{ border: "none", background: "transparent", color: "var(--jf-tertiary)", cursor: "pointer" }}
                      >
                        <Trash2 size={16} />
                      </button>
                    </>
                  }
                />
              ))}
            </div>
          )}

          <JewelPlate>
            <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
              <JewelSectionHeader
                title="hosts 文件实时预览"
                countText={snapshot.activeRoute === "vpn" ? "VPN 模式" : "本地模式"}
              />
              <pre className="jf-code-box">{hostsPreview(config, snapshot.activeRoute)}</pre>
            </div>
          </JewelPlate>
        </div>
      )}

      {showEndpointModal && (
        <EndpointModal
          key={editingEndpoint?.id ?? "new"}
          existing={editingEndpoint}
          onClose={() => setShowEndpointModal(false)}
          onSave={async (ep) => {
            const updated = structuredClone(config);
            const idx = updated.endpoints.findIndex((x) => x.id === ep.id);
            if (idx >= 0) updated.endpoints[idx] = ep;
            else updated.endpoints.push(ep);
            await onSaveConfig(updated);
          }}
        />
      )}

      {showServiceModal && (
        <ServiceModal
          key={editingService?.id ?? "new"}
          existing={editingService}
          endpoints={config.endpoints}
          onClose={() => setShowServiceModal(false)}
          onSave={async (svc) => {
            const updated = structuredClone(config);
            const idx = updated.services.findIndex((x) => x.id === svc.id);
            if (idx >= 0) updated.services[idx] = svc;
            else updated.services.push(svc);
            await onSaveConfig(updated);
          }}
        />
      )}

      {showAliasModal && (
        <AliasModal
          key={editingAlias?.id ?? "new"}
          existing={editingAlias}
          suggestedVip={nextAvailableVip(config)}
          endpoints={config.endpoints}
          onClose={() => setShowAliasModal(false)}
          onSave={async (alias) => {
            const updated = structuredClone(config);
            const idx = updated.hostAliases.findIndex((x) => x.id === alias.id);
            if (idx >= 0) updated.hostAliases[idx] = alias;
            else updated.hostAliases.push(alias);
            await onSaveConfig(updated);
          }}
        />
      )}

      {showImportModal && (
        <RulesImportModal
          online={online}
          config={config}
          onClose={() => setShowImportModal(false)}
          onSaveConfig={onSaveConfig}
          onToast={onToast}
        />
      )}

      {showExportModal && (
        <RulesExportModal
          config={config}
          onClose={() => setShowExportModal(false)}
          onToast={onToast}
        />
      )}
    </div>
  );
}

function EndpointModal({
  existing,
  onClose,
  onSave,
}: {
  existing: EndpointVar | null;
  onClose: () => void;
  onSave: (ep: EndpointVar) => Promise<void>;
}) {
  const [id, setId] = useState(existing?.id ?? "");
  const [name, setName] = useState(existing?.name ?? "");
  const [host, setHost] = useState(existing?.host ?? "");
  const [note, setNote] = useState(existing?.note ?? "");
  return (
    <ModalSheet title={existing ? "编辑公共节点" : "新增公共节点"} onClose={onClose} width={440}>
      <input className="jf-input mono" disabled={Boolean(existing)} placeholder="变量 ID（如 vpn-gw）" value={id} onChange={(e) => setId(e.target.value)} />
      <input className="jf-input" placeholder="显示名称" value={name} onChange={(e) => setName(e.target.value)} />
      <input className="jf-input mono" placeholder="IP 或内网域名" value={host} onChange={(e) => setHost(e.target.value)} />
      <input className="jf-input" placeholder="备注（可选）" value={note} onChange={(e) => setNote(e.target.value)} />
      <div style={{ display: "flex", justifyContent: "flex-end", gap: 10 }}>
        <SelectorChip title="取消" onClick={onClose} />
        <SelectorChip
          title="保存"
          selected
          disabled={!id.trim() || !host.trim()}
          onClick={async () => {
            await onSave({ id: id.trim(), name: name.trim() || id.trim(), host: host.trim(), note: note.trim() });
            onClose();
          }}
        />
      </div>
    </ModalSheet>
  );
}

function ServiceModal({
  existing,
  endpoints,
  onClose,
  onSave,
}: {
  existing: ServiceRule | null;
  endpoints: EndpointVar[];
  onClose: () => void;
  onSave: (svc: ServiceRule) => Promise<void>;
}) {
  const [id, setId] = useState(existing?.id ?? "");
  const [name, setName] = useState(existing?.name ?? "");
  const [domains, setDomains] = useState(existing?.domains.join(", ") ?? "");
  const [tlsDomains, setTlsDomains] = useState(existing?.tlsDomains.join(", ") ?? "");
  const [localUpstream, setLocalUpstream] = useState(existing?.local.upstream ?? "http://");
  const [localPrefix, setLocalPrefix] = useState(existing?.local.pathPrefix ?? "");
  const [localHost, setLocalHost] = useState(existing?.local.overrideHost ?? "");
  const [vpnUpstream, setVpnUpstream] = useState(existing?.vpn.upstream ?? "http://");
  const [vpnPrefix, setVpnPrefix] = useState(existing?.vpn.pathPrefix ?? "");
  const [vpnHost, setVpnHost] = useState(existing?.vpn.overrideHost ?? "");
  const [stripHsts, setStripHsts] = useState(
    existing?.local.stripResponseHeaders.some((h) => h.toLowerCase() === "strict-transport-security") ?? true
  );
  const split = (s: string) => s.split(",").map((x) => x.trim()).filter(Boolean);

  return (
    <ModalSheet title={existing ? "编辑 HTTP/HTTPS 服务" : "新增 HTTP/HTTPS 服务"} onClose={onClose} width={560}>
      {endpoints.length > 0 && (
        <div className="jf-mono" style={{ color: "var(--jf-tertiary)" }}>
          可用变量：{endpoints.map((e) => `\${${e.id}}`).join("  ")}
        </div>
      )}
      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
        <input className="jf-input mono" disabled={Boolean(existing)} placeholder="服务 ID" value={id} onChange={(e) => setId(e.target.value)} />
        <input className="jf-input" placeholder="显示名称" value={name} onChange={(e) => setName(e.target.value)} />
      </div>
      <input className="jf-input mono" placeholder="访问域名（逗号分隔）" value={domains} onChange={(e) => setDomains(e.target.value)} />
      <input className="jf-input mono" placeholder="启用本地 HTTPS 域名（逗号分隔）" value={tlsDomains} onChange={(e) => setTlsDomains(e.target.value)} />
      <div className="jf-row-title">本地线路</div>
      <input className="jf-input mono" placeholder="上游地址" value={localUpstream} onChange={(e) => setLocalUpstream(e.target.value)} />
      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
        <input className="jf-input mono" placeholder="路径前缀（可选）" value={localPrefix} onChange={(e) => setLocalPrefix(e.target.value)} />
        <input className="jf-input mono" placeholder="覆盖 Host 头（可选）" value={localHost} onChange={(e) => setLocalHost(e.target.value)} />
      </div>
      <div className="jf-row-title">VPN 线路</div>
      <input className="jf-input mono" placeholder="上游地址" value={vpnUpstream} onChange={(e) => setVpnUpstream(e.target.value)} />
      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
        <input className="jf-input mono" placeholder="路径前缀（如 /gitlab）" value={vpnPrefix} onChange={(e) => setVpnPrefix(e.target.value)} />
        <input className="jf-input mono" placeholder="覆盖 Host 头（可选）" value={vpnHost} onChange={(e) => setVpnHost(e.target.value)} />
      </div>
      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between" }}>
        <span className="jf-body" style={{ color: "var(--jf-ink)" }}>剥离 Strict-Transport-Security 响应头</span>
        <JewelSwitch checked={stripHsts} onChange={setStripHsts} />
      </div>
      <div style={{ display: "flex", justifyContent: "flex-end", gap: 10 }}>
        <SelectorChip title="取消" onClick={onClose} />
        <SelectorChip
          title="保存"
          selected
          disabled={!id.trim() || !name.trim() || split(domains).length === 0}
          onClick={async () => {
            const doms = split(domains);
            const strip = stripHsts ? ["Strict-Transport-Security"] : [];
            await onSave({
              id: id.trim(),
              name: name.trim(),
              enabled: existing?.enabled ?? true,
              domains: doms,
              tlsDomains: split(tlsDomains),
              openUrl: `http://${doms[0]}/`,
              local: {
                upstream: localUpstream.trim(),
                pathPrefix: localPrefix.trim(),
                overrideHost: localHost.trim() || null,
                stripResponseHeaders: strip,
              },
              vpn: {
                upstream: vpnUpstream.trim(),
                pathPrefix: vpnPrefix.trim(),
                overrideHost: vpnHost.trim() || null,
                stripResponseHeaders: strip,
              },
            });
            onClose();
          }}
        />
      </div>
    </ModalSheet>
  );
}

function AliasModal({
  existing,
  suggestedVip,
  endpoints,
  onClose,
  onSave,
}: {
  existing: HostAlias | null;
  suggestedVip: string;
  endpoints: EndpointVar[];
  onClose: () => void;
  onSave: (a: HostAlias) => Promise<void>;
}) {
  const [name, setName] = useState(existing?.name ?? "");
  const [domain, setDomain] = useState(existing?.domain ?? "");
  const [mode, setMode] = useState<HostAliasMode>(existing?.mode ?? "direct-hosts");
  const [localHost, setLocalHost] = useState(existing?.localHost ?? "");
  const [vpnHost, setVpnHost] = useState(existing?.vpnHost ?? "");
  const [vip, setVip] = useState(existing?.vip ?? suggestedVip);
  const [listenPort, setListenPort] = useState(String(existing?.listenPort ?? 3306));
  const [localTarget, setLocalTarget] = useState(existing?.localTarget ?? "");
  const [vpnTarget, setVpnTarget] = useState(existing?.vpnTarget ?? "");
  const [note, setNote] = useState(existing?.note ?? "");

  return (
    <ModalSheet title={existing ? "编辑内网主机域名" : "新增内网主机域名"} onClose={onClose} width={540}>
      {endpoints.length > 0 && (
        <div className="jf-mono" style={{ color: "var(--jf-tertiary)" }}>
          可用变量：{endpoints.map((e) => `\${${e.id}}`).join("  ")}
        </div>
      )}
      <div style={{ display: "flex", gap: 8 }}>
        <SelectorChip title="Hosts 直连" selected={mode === "direct-hosts"} onClick={() => setMode("direct-hosts")} />
        <SelectorChip title="TCP 端口转发" selected={mode === "tcp-proxy"} onClick={() => setMode("tcp-proxy")} />
      </div>
      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
        <input className="jf-input" placeholder="显示名称" value={name} onChange={(e) => setName(e.target.value)} />
        <input className="jf-input mono" placeholder="自定义域名" value={domain} onChange={(e) => setDomain(e.target.value)} />
      </div>
      {mode === "direct-hosts" ? (
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
          <input className="jf-input mono" placeholder="本地 IP / 主机" value={localHost} onChange={(e) => setLocalHost(e.target.value)} />
          <input className="jf-input mono" placeholder="VPN IP / 主机（留空同本地）" value={vpnHost} onChange={(e) => setVpnHost(e.target.value)} />
        </div>
      ) : (
        <>
          <div style={{ display: "grid", gridTemplateColumns: "1fr 120px", gap: 10 }}>
            <input className="jf-input mono" placeholder="回环 VIP (127.0.10.x)" value={vip} onChange={(e) => setVip(e.target.value)} />
            <input className="jf-input mono" placeholder="监听端口" value={listenPort} onChange={(e) => setListenPort(e.target.value)} />
          </div>
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
            <input className="jf-input mono" placeholder="本地目标 host:port" value={localTarget} onChange={(e) => setLocalTarget(e.target.value)} />
            <input className="jf-input mono" placeholder="VPN 目标 host:port" value={vpnTarget} onChange={(e) => setVpnTarget(e.target.value)} />
          </div>
        </>
      )}
      <input className="jf-input" placeholder="备注（可选）" value={note} onChange={(e) => setNote(e.target.value)} />
      <div style={{ display: "flex", justifyContent: "flex-end", gap: 10 }}>
        <SelectorChip title="取消" onClick={onClose} />
        <SelectorChip
          title="保存"
          selected
          disabled={!domain.trim()}
          onClick={async () => {
            const cleanDom = domain.trim().toLowerCase();
            await onSave({
              id: existing?.id ?? cleanDom.replace(/\./g, "-"),
              name: name.trim() || cleanDom,
              domain: cleanDom,
              enabled: existing?.enabled ?? true,
              mode,
              localHost: mode === "direct-hosts" ? localHost.trim() : null,
              vpnHost: mode === "direct-hosts" ? vpnHost.trim() || localHost.trim() : null,
              vip: mode === "tcp-proxy" ? vip.trim() : null,
              listenPort: mode === "tcp-proxy" ? Number(listenPort) || 3306 : null,
              localTarget: mode === "tcp-proxy" ? localTarget.trim() : null,
              vpnTarget: mode === "tcp-proxy" ? vpnTarget.trim() || localTarget.trim() : null,
              note: note.trim(),
            });
            onClose();
          }}
        />
      </div>
    </ModalSheet>
  );
}

export function RulesExportModal({
  config,
  onClose,
  onToast,
}: {
  config: AppConfig;
  onClose: () => void;
  onToast: (msg: string, isError?: boolean) => void;
}) {
  const jsonText = exportRulesJson(config);

  const handleSaveFile = async () => {
    try {
      const targetPath = await save({
        defaultPath: "bossvpn-rules.json",
        filters: [{ name: "BossVPN Rules JSON", extensions: ["json"] }],
      });
      if (!targetPath) return;
      await api.writeTextFile(targetPath, jsonText);
      onToast("已导出团队规则 JSON");
      onClose();
    } catch (err) {
      onToast(`导出失败：${String(err)}`, true);
    }
  };

  return (
    <ModalSheet title="导出团队规则" onClose={onClose} width={580}>
      <div className="jf-caption">
        仅导出公共节点、HTTP/HTTPS 服务、内网主机域名、快捷导航与自定义分流网段，不含任何个人账号密码或 .ovpn 证书。
      </div>
      <pre className="jf-code-box" style={{ maxHeight: 300, overflowY: "auto" }}>
        {jsonText}
      </pre>
      <div style={{ display: "flex", gap: 10 }}>
        <SelectorChip
          title="一键复制 JSON"
          icon={<Copy size={13} />}
          onClick={() => {
            navigator.clipboard.writeText(jsonText);
            onToast("已复制规则 JSON");
          }}
        />
        <SelectorChip
          title="保存为 .json 文件…"
          icon={<Upload size={13} />}
          selected
          onClick={() => void handleSaveFile()}
        />
        <div style={{ flex: 1 }} />
        <SelectorChip title="关闭" onClick={onClose} />
      </div>
    </ModalSheet>
  );
}

export function RulesImportModal({
  online,
  config,
  onClose,
  onSaveConfig,
  onToast,
}: {
  online: boolean;
  config: AppConfig;
  onClose: () => void;
  onSaveConfig: (cfg: AppConfig) => Promise<boolean>;
  onToast: (msg: string, isError?: boolean) => void;
}) {
  const [rawJson, setRawJson] = useState("");
  const [replaceExisting, setReplaceExisting] = useState(true);
  const [isSaving, setIsSaving] = useState(false);

  let parsedBundle: RulesBundle | null = null;
  let parseError: string | null = null;
  if (rawJson.trim()) {
    try {
      parsedBundle = parseRulesBundle(rawJson);
    } catch (err) {
      parseError = err instanceof Error ? err.message : String(err);
    }
  }

  const handlePickFile = async () => {
    try {
      const selected = await open({
        multiple: false,
        filters: [{ name: "JSON", extensions: ["json", "txt"] }],
      });
      if (!selected || typeof selected !== "string") return;
      const text = await api.readTextFile(selected);
      setRawJson(text);
    } catch (err) {
      onToast(`读取文件失败：${String(err)}`, true);
    }
  };

  const handlePasteClipboard = async () => {
    try {
      const text = await navigator.clipboard.readText();
      if (text) setRawJson(text);
    } catch {
      onToast("无法读取剪贴板，请直接粘贴到文本框", true);
    }
  };

  const handleConfirm = async () => {
    if (!parsedBundle) return;
    setIsSaving(true);
    try {
      const updated = applyRulesBundle(config, parsedBundle, replaceExisting);
      const ok = await onSaveConfig(updated);
      if (ok) {
        onToast("团队规则已导入并热生效");
        onClose();
      }
    } finally {
      setIsSaving(false);
    }
  };

  return (
    <ModalSheet title="导入团队规则" onClose={onClose} width={600}>
      <div className="jf-caption">
        仅导入公共节点、服务、域名、快捷导航与自定义网段，不会覆盖你本机的 .ovpn、用户名或系统凭据密码。
      </div>
      <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
        <SelectorChip
          title="覆盖团队规则（推荐）"
          selected={replaceExisting}
          onClick={() => setReplaceExisting(true)}
        />
        <SelectorChip
          title="增量合并（保留已有）"
          selected={!replaceExisting}
          onClick={() => setReplaceExisting(false)}
        />
        <div style={{ flex: 1 }} />
        <SelectorChip
          title="选择 JSON 文件…"
          icon={<FolderOpen size={13} />}
          onClick={() => void handlePickFile()}
        />
        <SelectorChip
          title="从剪贴板粘贴"
          icon={<ClipboardPaste size={13} />}
          onClick={() => void handlePasteClipboard()}
        />
      </div>
      <textarea
        className="jf-textarea"
        placeholder="粘贴或选择 BossVPN 导出的规则 JSON…"
        value={rawJson}
        onChange={(e) => setRawJson(e.target.value)}
      />
      {parsedBundle ? (
        <div className="jf-caption">
          解析成功：{parsedBundle.endpoints.length} 节点 · {parsedBundle.services.length} 服务 ·{" "}
          {parsedBundle.hostAliases.length} 主机别名 · {parsedBundle.quickLinks.length} 快捷导航 ·{" "}
          {parsedBundle.customRoutes.length} 网段
        </div>
      ) : parseError ? (
        <div className="jf-caption" style={{ color: "var(--jf-amber-gold)" }}>
          JSON 解析失败：{parseError}
        </div>
      ) : (
        <div className="jf-caption" style={{ color: "var(--jf-tertiary)" }}>
          请选择团队规则 .json 文件，或粘贴 BossVPN 导出的规则 JSON。
        </div>
      )}
      <div style={{ display: "flex", justifyContent: "flex-end", gap: 10 }}>
        <SelectorChip title="取消" onClick={onClose} />
        <SelectorChip
          title={isSaving ? "导入中…" : "确认导入并热生效"}
          selected
          disabled={!parsedBundle || isSaving || !online}
          onClick={() => void handleConfirm()}
        />
      </div>
    </ModalSheet>
  );
}
