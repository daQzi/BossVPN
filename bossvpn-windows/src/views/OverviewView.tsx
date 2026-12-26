import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import {
  AlertCircle,
  ClipboardPaste,
  Download,
  FilePlus2,
  Lock,
  Plus,
  RefreshCw,
  Shield,
} from "lucide-react";
import { RulesImportModal } from "./ServicesView";
import { api } from "../api";
import {
  activeProfile,
  effectiveQuickLinks,
  formatRate,
  resolveQuickLinkUrl,
  visibleQuickLinks,
  type AppConfig,
  type JewelFamily,
  type MainTab,
  type QuickLink,
  type QuickLinkVisibility,
  type RuntimeSnapshot,
  type ServicesSubTab,
} from "../types";
import {
  FacetTile,
  JewelPlate,
  JewelSectionHeader,
  JewelSwatch,
  JewelSwitch,
  LinkIcon,
  ModalSheet,
  PrimaryPillButton,
  RecentChip,
  SelectorChip,
  WellPillButton,
} from "../components/JewelComponents";

const ICON_CHOICES = [
  "arrow.up.right",
  "globe",
  "chevron.left.forwardslash.chevron.right",
  "cube.box",
  "server.rack",
  "terminal",
  "doc.text",
  "bubble.left",
  "chart.bar",
  "bolt",
  "wrench",
  "star",
];

const FAMILIES: JewelFamily[] = ["teal", "violet", "plum", "navy", "amber"];

export function OverviewView({
  online,
  snapshot,
  config,
  isBusy,
  isInstalling,
  onConnect,
  onDisconnect,
  onSaveConfig,
  onImportOvpn,
  onInstallService,
  onRefresh,
  onOpenTab,
  onOpenServicesSubTab,
  onToast,
}: {
  online: boolean;
  snapshot: RuntimeSnapshot;
  config: AppConfig;
  isBusy: boolean;
  isInstalling: boolean;
  onConnect: () => void;
  onDisconnect: () => void;
  onSaveConfig: (cfg: AppConfig) => Promise<boolean>;
  onImportOvpn: (content: string, name: string | null, username: string | null) => Promise<void>;
  onInstallService: () => void;
  onRefresh: () => void;
  onOpenTab: (t: MainTab) => void;
  onOpenServicesSubTab: (s: ServicesSubTab) => void;
  onToast: (msg: string, isError?: boolean) => void;
}) {
  const profile = activeProfile(config);
  const [username, setUsername] = useState(profile?.username ?? "");
  const [password, setPassword] = useState("");
  const [hasStored, setHasStored] = useState(false);
  const [overrideEnabled, setOverrideEnabled] = useState(Boolean(profile?.remoteOverride));
  const [overrideHost, setOverrideHost] = useState(profile?.remoteOverride?.host ?? "");
  const [overridePort, setOverridePort] = useState(String(profile?.remoteOverride?.port ?? 19797));
  const [overrideProto, setOverrideProto] = useState(profile?.remoteOverride?.proto ?? "udp");
  const [connectTimeout, setConnectTimeout] = useState(String(config.vpn.connectTimeoutSeconds));
  const [disconnectTimeout, setDisconnectTimeout] = useState(
    String(config.vpn.disconnectTimeoutSeconds)
  );

  const [showAllLinks, setShowAllLinks] = useState(false);
  const [editingLink, setEditingLink] = useState<QuickLink | null>(null);
  const [showLinkModal, setShowLinkModal] = useState(false);
  const [showPasteModal, setShowPasteModal] = useState(false);
  const [showRulesImportModal, setShowRulesImportModal] = useState(false);
  const [contextMenu, setContextMenu] = useState<{ x: number; y: number; link: QuickLink } | null>(
    null
  );

  useEffect(() => {
    const p = activeProfile(config);
    setUsername(p?.username ?? "");
    setOverrideEnabled(Boolean(p?.remoteOverride));
    setOverrideHost(p?.remoteOverride?.host ?? "");
    setOverridePort(String(p?.remoteOverride?.port ?? 19797));
    setOverrideProto(p?.remoteOverride?.proto ?? "udp");
    setConnectTimeout(String(config.vpn.connectTimeoutSeconds));
    setDisconnectTimeout(String(config.vpn.disconnectTimeoutSeconds));

    if (p && p.username) {
      api
        .hasSavedPassword(p.keychainService, p.id, p.username)
        .then(setHasStored)
        .catch(() => setHasStored(false));
    } else {
      setHasStored(false);
    }
  }, [config]);

  useEffect(() => {
    const close = () => setContextMenu(null);
    window.addEventListener("click", close);
    return () => window.removeEventListener("click", close);
  }, []);

  const isVpn = snapshot.activeRoute === "vpn";
  const allLinks = effectiveQuickLinks(config);
  const shownLinks = visibleQuickLinks(config, snapshot.activeRoute, showAllLinks);

  const headline = !online
    ? "服务未启动"
    : snapshot.status === "VPN_READY"
      ? "已连接公司 VPN"
      : snapshot.status === "CONNECTING"
        ? "正在连接 VPN…"
        : snapshot.status === "RECONNECTING"
          ? "正在重连 VPN…"
          : snapshot.status === "DISCONNECTING"
            ? "正在断开 VPN…"
            : snapshot.status === "DEGRADED"
              ? snapshot.proxyHttpListening
                ? "未连接"
                : "本地代理未就绪"
              : "未连接";

  const vpnTileSubtitle = !online
    ? "服务未启动"
    : snapshot.status === "VPN_READY"
      ? `${snapshot.tunnelIp ?? "已连接"} · 查看日志`
      : snapshot.status === "CONNECTING" || snapshot.status === "RECONNECTING"
        ? "正在连接 · 查看日志"
        : snapshot.status === "DISCONNECTING"
          ? "正在断开 · 查看日志"
          : "未连接 · 查看日志";

  const vpnTileBadge = !online
    ? "离线"
    : snapshot.status === "VPN_READY"
      ? "已连接"
      : snapshot.status === "CONNECTING" || snapshot.status === "RECONNECTING"
        ? "连接中"
        : snapshot.status === "DISCONNECTING"
          ? "断开中"
          : "未连接";

  const subtitle = !online
    ? "点击下方按钮完成 Windows 服务安装（无需安装 OpenVPN Connect）"
    : snapshot.status === "VPN_READY"
      ? `虚拟 IP ${snapshot.tunnelIp ?? "-"} · ↓ ${formatRate(snapshot.rateInBps)} ↑ ${formatRate(snapshot.rateOutBps)}`
      : `${snapshot.proxyHttpListening ? "HTTP 80" : "HTTP 离线"} · ${snapshot.proxyHttpsListening ? "HTTPS 443" : "HTTPS 离线"} · ${snapshot.hostsSynced ? "Hosts 已同步" : "Hosts 待同步"}`;

  const handlePickOvpn = async () => {
    try {
      const selected = await open({
        multiple: false,
        filters: [{ name: "OpenVPN Config", extensions: ["ovpn", "conf"] }],
      });
      if (typeof selected === "string") {
        const content = await api.readTextFile(selected);
        const name = selected.split(/[/\\]/).pop()?.replace(/\.ovpn$/i, "") ?? "公司内网 (OpenVPN)";
        await onImportOvpn(content, name, username.trim() || null);
      }
    } catch (e) {
      onToast(`导入失败：${String(e)}`, true);
    }
  };

  const handleSaveCredentials = async () => {
    const cleanUser = username.trim();
    const profId = profile?.id ?? "company-ovpn";
    const service = profile?.keychainService ?? "com.bossvpn.vpn";

    if (password && cleanUser) {
      try {
        await api.saveCredentials(service, profId, cleanUser, password);
        setHasStored(true);
      } catch (e) {
        onToast(`凭据保存失败：${String(e)}`, true);
        return;
      }
    }

    const updated: AppConfig = structuredClone(config);
    const ct = Number(connectTimeout);
    const dt = Number(disconnectTimeout);
    if (ct > 0) updated.vpn.connectTimeoutSeconds = Math.floor(ct);
    if (dt > 0) updated.vpn.disconnectTimeoutSeconds = Math.floor(dt);

    const target = updated.vpn.profiles.find((p) => p.id === updated.vpn.activeProfileId);
    if (target) {
      target.username = cleanUser;
      const portNum = Number(overridePort);
      if (overrideEnabled && overrideHost.trim() && portNum > 0 && portNum <= 65535) {
        target.remoteOverride = {
          host: overrideHost.trim(),
          port: Math.floor(portNum),
          proto: overrideProto,
        };
      } else {
        target.remoteOverride = null;
      }
    }
    setPassword("");
    await onSaveConfig(updated);
  };

  const handleSaveQuickLink = async (link: QuickLink) => {
    const updated: AppConfig = structuredClone(config);
    const list =
      updated.quickLinks && updated.quickLinks.length > 0
        ? [...updated.quickLinks]
        : effectiveQuickLinks(updated);
    const idx = list.findIndex((item) => item.id === link.id);
    if (idx >= 0) {
      list[idx] = link;
    } else {
      list.push(link);
    }
    updated.quickLinks = list;
    await onSaveConfig(updated);
  };

  const handleDeleteQuickLink = async (id: string) => {
    const updated: AppConfig = structuredClone(config);
    const list =
      updated.quickLinks && updated.quickLinks.length > 0
        ? [...updated.quickLinks]
        : effectiveQuickLinks(updated);
    updated.quickLinks = list.filter((item) => item.id !== id);
    await onSaveConfig(updated);
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 18 }}>
      {/* Bare header */}
      <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
        <JewelSwatch family="teal" size={26}>
          <Shield size={14} />
        </JewelSwatch>
        <span className="jf-row-title">BossVPN</span>
        <span className="jf-caption" style={{ marginLeft: 4 }}>
          Windows
        </span>
        <div style={{ flex: 1 }} />
        <span className="jf-meta">Daemon v{snapshot.daemonVersion}</span>
        <button
          onClick={onRefresh}
          title="刷新状态"
          style={{
            width: 32,
            height: 32,
            border: "none",
            background: "transparent",
            color: "var(--jf-ink)",
            cursor: "pointer",
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
          }}
        >
          <RefreshCw size={16} />
        </button>
      </div>

      {/* Display title + sole explicit VPN toggle capsule */}
      <div
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          gap: 16,
        }}
      >
        <div style={{ minWidth: 0, flex: 1 }}>
          <div className="jf-display">{headline}</div>
          <div className="jf-body" style={{ marginTop: 6, fontVariantNumeric: "tabular-nums" }}>
            {subtitle}
          </div>
          {online && snapshot.status === "DEGRADED" && snapshot.lastError && (
            <div
              style={{
                display: "flex",
                alignItems: "flex-start",
                gap: 6,
                marginTop: 6,
              }}
            >
              <AlertCircle size={13} color="var(--jf-amber-gold)" style={{ flexShrink: 0, marginTop: 2 }} />
              <span className="jf-caption" style={{ color: "var(--jf-secondary)" }}>
                上次连接未完成：{snapshot.lastError}
              </span>
            </div>
          )}
        </div>
        {online && (
          <div style={{ width: 176, flexShrink: 0 }}>
            {snapshot.status === "VPN_READY" || snapshot.status === "RECONNECTING" ? (
              <WellPillButton
                title="断开公司 VPN"
                destructive
                disabled={isBusy}
                height={44}
                onClick={onDisconnect}
              />
            ) : (
              <PrimaryPillButton
                title={snapshot.status === "CONNECTING" ? "连接中…" : "连接公司 VPN"}
                icon={<Lock size={15} />}
                loading={snapshot.status === "CONNECTING" || isBusy}
                height={44}
                onClick={onConnect}
              />
            )}
          </div>
        )}
      </div>

      {/* Onboarding banner when service offline */}
      {!online && (
        <div
          style={{
            background: "linear-gradient(180deg, var(--jf-amber), var(--jf-amber-deep))",
            borderRadius: "var(--jf-radius-card)",
            padding: 20,
            display: "flex",
            alignItems: "center",
            gap: 16,
          }}
        >
          <Shield size={26} color="#F2C14E" style={{ flexShrink: 0 }} />
          <div style={{ flex: 1 }}>
            <div className="jf-section-title">首次使用引导</div>
            <div className="jf-body" style={{ color: "var(--jf-on-jewel-caption)", marginTop: 4 }}>
              授权一次 UAC 即可安装 Windows 后台服务、内置 OpenVPN/WinTUN、公司默认模板及本地 HTTPS 根证书。
            </div>
          </div>
          <div style={{ width: 170, flexShrink: 0 }}>
            <PrimaryPillButton
              title={isInstalling ? "安装中…" : "一键安装服务"}
              loading={isInstalling}
              height={44}
              onClick={onInstallService}
            />
          </div>
        </div>
      )}

      {/* VPN-aware Quick Navigation row */}
      <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
        <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
          <span style={{ fontSize: 12.5, fontWeight: 600, color: "var(--jf-ink)" }}>快捷导航</span>
          <span className="jf-caption">
            {isVpn
              ? `VPN 模式 · ${visibleQuickLinks(config, "vpn").length}/${allLinks.length}`
              : `本地模式 · ${visibleQuickLinks(config, "local").length}/${allLinks.length}`}
          </span>
          <div style={{ flex: 1 }} />
          <SelectorChip
            title={showAllLinks ? "显示全部" : "仅当前模式"}
            selected={showAllLinks}
            onClick={() => setShowAllLinks((v) => !v)}
          />
          <SelectorChip
            title="新增导航"
            icon={<Plus size={13} />}
            selected
            disabled={!online}
            onClick={() => {
              setEditingLink(null);
              setShowLinkModal(true);
            }}
          />
        </div>

        <div
          style={{
            display: "flex",
            gap: 8,
            overflowX: "auto",
            paddingBottom: 2,
          }}
        >
          {shownLinks.map((link) => {
            const activeForMode =
              link.visibility === "always" ||
              (link.visibility === "vpn-only" && isVpn) ||
              (link.visibility === "local-only" && !isVpn);
            const badge =
              link.visibility === "vpn-only"
                ? "VPN"
                : link.visibility === "local-only"
                  ? "本地"
                  : link.vpnUrl
                    ? "双址"
                    : undefined;
            return (
              <RecentChip
                key={link.id}
                family={link.family}
                icon={link.icon}
                label={link.name}
                modeBadge={badge}
                dimmed={showAllLinks && !activeForMode}
                onClick={() => api.openUrl(resolveQuickLinkUrl(link, config, snapshot.activeRoute))}
                onContextMenu={(e) => {
                  e.preventDefault();
                  setContextMenu({ x: e.clientX, y: e.clientY, link });
                }}
              />
            );
          })}

          {(!profile || !profile.ovpnPath) && (
            <RecentChip
              family="amber"
              icon="doc.text"
              label="导入 .ovpn"
              onClick={() => online && handlePickOvpn()}
            />
          )}

          {snapshot.uncoveredTargets.length > 0 && (
            <RecentChip
              family="amber"
              icon="bolt"
              label={`${snapshot.uncoveredTargets.length} 个未覆盖`}
              onClick={() => onOpenTab("routes")}
            />
          )}
        </div>
      </div>

      {/* 2x2 Jewel Facet Tile Wall */}
      <div
        style={{
          display: "grid",
          gridTemplateColumns: "1fr 1fr",
          gap: "var(--jf-tile-gap)",
        }}
      >
        <FacetTile
          family="teal"
          title="VPN 隧道"
          subtitle={vpnTileSubtitle}
          badge={vpnTileBadge}
          onClick={() => onOpenTab("logs")}
        />
        <FacetTile
          family="violet"
          title="服务路由"
          subtitle={`${config.services.length} 个服务 · ${config.endpoints.length} 个节点`}
          onClick={() => onOpenServicesSubTab("http")}
        />
        <FacetTile
          family="plum"
          title="内网域名"
          subtitle={`${config.hostAliases.length} 个主机别名`}
          onClick={() => onOpenServicesSubTab("aliases")}
        />
        <FacetTile
          family="navy"
          title="分流网段"
          subtitle={`${snapshot.effectiveVpnRoutes.length} 条生效网段`}
          badge={
            snapshot.uncoveredTargets.length > 0
              ? `${snapshot.uncoveredTargets.length} 项待补`
              : undefined
          }
          onClick={() => onOpenTab("routes")}
        />
      </div>

      {/* Credentials & .ovpn plate */}
      <JewelPlate>
        <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
          <JewelSectionHeader
            family="teal"
            title="配置文件与账号密码"
            countText={hasStored ? "已存入系统凭据管理器" : "未存密码"}
          />

          <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
            <div style={{ flex: 1, minWidth: 0 }}>
              <div className="jf-row-title">{profile?.name ?? "公司内网 (OpenVPN)"}</div>
              {profile?.ovpnPath ? (
                <div className="jf-mono jf-selectable" style={{ color: "var(--jf-tertiary)", marginTop: 2, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                  {profile.ovpnPath}
                </div>
              ) : (
                <div className="jf-caption" style={{ color: "var(--jf-amber-gold)", marginTop: 2 }}>
                  尚未导入含 &lt;ca&gt;、&lt;cert&gt;、&lt;key&gt;、&lt;tls-crypt&gt; 的 .ovpn 文件
                </div>
              )}
            </div>
            <SelectorChip
              title="导入规则"
              icon={<Download size={13} />}
              disabled={!online}
              onClick={() => setShowRulesImportModal(true)}
            />
            <SelectorChip
              title="粘贴 .ovpn"
              icon={<ClipboardPaste size={13} />}
              disabled={!online}
              onClick={() => setShowPasteModal(true)}
            />
            <SelectorChip
              title="导入文件"
              icon={<FilePlus2 size={13} />}
              selected={!profile?.ovpnPath}
              disabled={!online}
              onClick={handlePickOvpn}
            />
          </div>

          <div style={{ height: 1, background: "var(--jf-hairline)" }} />

          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12 }}>
            <div>
              <div className="jf-caption" style={{ marginBottom: 6, color: "var(--jf-secondary)" }}>
                用户名
              </div>
              <input
                className="jf-input"
                placeholder="公司 VPN 用户名"
                value={username}
                onChange={(e) => setUsername(e.target.value)}
              />
            </div>
            <div>
              <div className="jf-caption" style={{ marginBottom: 6, color: "var(--jf-secondary)" }}>
                密码（Windows 凭据管理器加密托管）
              </div>
              <input
                className="jf-input"
                type="password"
                placeholder={hasStored ? "留空保持已存密码不变" : "输入公司 VPN 密码"}
                value={password}
                onChange={(e) => setPassword(e.target.value)}
              />
            </div>
          </div>

          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between" }}>
            <span className="jf-caption">密码仅存本机系统凭据管理器，连接时内存传递，不落盘。</span>
            <SelectorChip title="保存账号密码" selected disabled={!online} onClick={handleSaveCredentials} />
          </div>
        </div>
      </JewelPlate>

      {/* Remote override & timeout plate */}
      <JewelPlate>
        <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
          <JewelSectionHeader family="navy" title="服务端入口覆盖与超时" />
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between" }}>
            <span className="jf-body" style={{ color: "var(--jf-ink)" }}>
              覆盖 .ovpn 中的 remote 公网地址与端口
            </span>
            <JewelSwitch checked={overrideEnabled} onChange={setOverrideEnabled} />
          </div>

          {overrideEnabled && (
            <div style={{ display: "flex", gap: 10, alignItems: "center" }}>
              <input
                className="jf-input mono"
                placeholder="IP 或域名 (例如 203.0.113.10)"
                value={overrideHost}
                onChange={(e) => setOverrideHost(e.target.value)}
              />
              <input
                className="jf-input mono"
                style={{ width: 96 }}
                placeholder="端口"
                value={overridePort}
                onChange={(e) => setOverridePort(e.target.value)}
              />
              <SelectorChip title="UDP" selected={overrideProto === "udp"} onClick={() => setOverrideProto("udp")} />
              <SelectorChip title="TCP" selected={overrideProto === "tcp"} onClick={() => setOverrideProto("tcp")} />
            </div>
          )}

          <div style={{ display: "flex", alignItems: "center", gap: 14 }}>
            <span className="jf-caption" style={{ color: "var(--jf-secondary)" }}>
              连接超时(秒)
            </span>
            <input
              className="jf-input mono"
              style={{ width: 72 }}
              value={connectTimeout}
              onChange={(e) => setConnectTimeout(e.target.value)}
            />
            <span className="jf-caption" style={{ color: "var(--jf-secondary)" }}>
              断开超时(秒)
            </span>
            <input
              className="jf-input mono"
              style={{ width: 72 }}
              value={disconnectTimeout}
              onChange={(e) => setDisconnectTimeout(e.target.value)}
            />
            <div style={{ flex: 1 }} />
            <SelectorChip title="保存连接设置" disabled={!online} onClick={handleSaveCredentials} />
          </div>
        </div>
      </JewelPlate>

      {/* Right-click context menu for QuickLink chips */}
      {contextMenu && (
        <div
          style={{
            position: "fixed",
            left: contextMenu.x,
            top: contextMenu.y,
            background: "var(--jf-raised)",
            border: "1px solid var(--jf-hairline)",
            borderRadius: 14,
            padding: 6,
            minWidth: 148,
            zIndex: 60,
            display: "flex",
            flexDirection: "column",
            gap: 2,
          }}
        >
          {[
            {
              label: "打开地址",
              onClick: () =>
                api.openUrl(resolveQuickLinkUrl(contextMenu.link, config, snapshot.activeRoute)),
            },
            {
              label: "复制当前地址",
              onClick: () => {
                const url = resolveQuickLinkUrl(contextMenu.link, config, snapshot.activeRoute);
                navigator.clipboard.writeText(url);
                onToast(`已复制 ${contextMenu.link.name} 地址`);
              },
            },
            {
              label: "编辑导航",
              onClick: () => {
                setEditingLink(contextMenu.link);
                setShowLinkModal(true);
              },
            },
            {
              label: "删除",
              onClick: () => handleDeleteQuickLink(contextMenu.link.id),
            },
          ].map((item) => (
            <button
              key={item.label}
              onClick={() => {
                item.onClick();
                setContextMenu(null);
              }}
              style={{
                textAlign: "left",
                padding: "8px 12px",
                border: "none",
                borderRadius: 8,
                background: "transparent",
                color: "var(--jf-ink)",
                fontSize: 13,
                cursor: "pointer",
              }}
            >
              {item.label}
            </button>
          ))}
        </div>
      )}

      {showRulesImportModal && (
        <RulesImportModal
          online={online}
          config={config}
          onClose={() => setShowRulesImportModal(false)}
          onSaveConfig={onSaveConfig}
          onToast={onToast}
        />
      )}

      {showPasteModal && (
        <OvpnPasteModal
          initialUsername={username}
          onClose={() => setShowPasteModal(false)}
          onImport={async (content, u, p) => {
            const profId = profile?.id ?? "company-ovpn";
            const svc = profile?.keychainService ?? "com.bossvpn.vpn";
            if (u.trim() && p) {
              await api.saveCredentials(svc, profId, u.trim(), p);
              setHasStored(true);
            }
            await onImportOvpn(content, profile?.name ?? "公司内网 (OpenVPN)", u.trim() || null);
          }}
        />
      )}

      {showLinkModal && (
        <QuickLinkModal
          key={editingLink?.id ?? "new"}
          existing={editingLink}
          endpoints={config.endpoints}
          onClose={() => setShowLinkModal(false)}
          onSave={handleSaveQuickLink}
        />
      )}
    </div>
  );
}

function OvpnPasteModal({
  initialUsername,
  onClose,
  onImport,
}: {
  initialUsername: string;
  onClose: () => void;
  onImport: (content: string, username: string, password: string) => Promise<void>;
}) {
  const [content, setContent] = useState("");
  const [username, setUsername] = useState(initialUsername);
  const [password, setPassword] = useState("");

  return (
    <ModalSheet title="粘贴 .ovpn 配置内容" onClose={onClose} width={600}>
      <div className="jf-body">完整粘贴含 &lt;ca&gt;、&lt;cert&gt;、&lt;key&gt;、&lt;tls-crypt&gt; 标签块的 .ovpn 文本。</div>
      <textarea
        className="jf-textarea"
        placeholder="client&#10;dev tun&#10;..."
        value={content}
        onChange={(e) => setContent(e.target.value)}
      />
      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12 }}>
        <input
          className="jf-input"
          placeholder="VPN 用户名（可选）"
          value={username}
          onChange={(e) => setUsername(e.target.value)}
        />
        <input
          className="jf-input"
          type="password"
          placeholder="VPN 密码（可选，存入系统凭据）"
          value={password}
          onChange={(e) => setPassword(e.target.value)}
        />
      </div>
      <div style={{ display: "flex", justifyContent: "flex-end", gap: 10 }}>
        <SelectorChip title="取消" onClick={onClose} />
        <SelectorChip
          title="导入并保存"
          selected
          disabled={!content.trim()}
          onClick={async () => {
            await onImport(content, username, password);
            onClose();
          }}
        />
      </div>
    </ModalSheet>
  );
}

function QuickLinkModal({
  existing,
  endpoints,
  onClose,
  onSave,
}: {
  existing: QuickLink | null;
  endpoints: AppConfig["endpoints"];
  onClose: () => void;
  onSave: (link: QuickLink) => Promise<void>;
}) {
  const [name, setName] = useState(existing?.name ?? "");
  const [visibility, setVisibility] = useState<QuickLinkVisibility>(existing?.visibility ?? "always");
  const [localUrl, setLocalUrl] = useState(existing?.localUrl ?? "https://");
  const [vpnUrl, setVpnUrl] = useState(existing?.vpnUrl ?? "");
  const [family, setFamily] = useState<string>(existing?.family ?? "violet");
  const [icon, setIcon] = useState(existing?.icon ?? "arrow.up.right");
  const [note, setNote] = useState(existing?.note ?? "");

  const canSave = Boolean(name.trim() && localUrl.trim());

  return (
    <ModalSheet title={existing ? "编辑快捷导航" : "新增快捷导航"} onClose={onClose}>
      <div className="jf-caption">可配置任意公司或常用网址；设置显示时机或双地址后，随 VPN 开关自动切换。</div>

      <div style={{ display: "flex", gap: 8 }}>
        <SelectorChip title="始终显示" selected={visibility === "always"} onClick={() => setVisibility("always")} />
        <SelectorChip title="仅 VPN 开启" selected={visibility === "vpn-only"} onClick={() => setVisibility("vpn-only")} />
        <SelectorChip title="仅未开 VPN" selected={visibility === "local-only"} onClick={() => setVisibility("local-only")} />
      </div>

      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12 }}>
        <input className="jf-input" placeholder="名称（如 GitLab / GitHub）" value={name} onChange={(e) => setName(e.target.value)} />
        <input className="jf-input" placeholder="备注（可选）" value={note} onChange={(e) => setNote(e.target.value)} />
      </div>

      <input
        className="jf-input mono"
        placeholder="默认 / 本地地址，如 https://github.com/"
        value={localUrl}
        onChange={(e) => setLocalUrl(e.target.value)}
      />
      <input
        className="jf-input mono"
        placeholder={
          endpoints.length > 0
            ? "VPN 开启时地址（可选，支持 ${vpn-gw}）"
            : "VPN 开启时地址（可选，留空同上方）"
        }
        value={vpnUrl}
        onChange={(e) => setVpnUrl(e.target.value)}
      />

      <div style={{ display: "flex", gap: 10, alignItems: "center" }}>
        {FAMILIES.map((fam) => (
          <button
            key={fam}
            onClick={() => setFamily(fam)}
            style={{
              padding: 2,
              borderRadius: 11,
              border: family === fam ? "2px solid #FFFFFF" : "2px solid transparent",
              background: "transparent",
              cursor: "pointer",
            }}
          >
            <JewelSwatch family={fam} size={30} />
          </button>
        ))}
      </div>

      <div style={{ display: "grid", gridTemplateColumns: "repeat(6, 1fr)", gap: 8 }}>
        {ICON_CHOICES.map((sym) => {
          const active = icon === sym;
          return (
            <button
              key={sym}
              onClick={() => setIcon(sym)}
              style={{
                height: 36,
                borderRadius: 10,
                border: "none",
                background: active ? "var(--jf-ink)" : "var(--jf-well)",
                color: active ? "var(--jf-stage)" : "var(--jf-ink)",
                display: "flex",
                alignItems: "center",
                justifyContent: "center",
                cursor: "pointer",
              }}
            >
              <LinkIcon name={sym} size={15} />
            </button>
          );
        })}
      </div>

      <div style={{ display: "flex", justifyContent: "flex-end", gap: 10, marginTop: 4 }}>
        <SelectorChip title="取消" onClick={onClose} />
        <SelectorChip
          title="保存导航"
          selected
          disabled={!canSave}
          onClick={async () => {
            const cleanName = name.trim();
            const slug = cleanName.toLowerCase().replace(/[^a-z0-9-]/g, "");
            const id = existing?.id ?? (slug ? `${slug}-${Date.now() % 100000}` : `link-${Date.now() % 100000}`);
            await onSave({
              id,
              name: cleanName,
              visibility,
              localUrl: localUrl.trim(),
              vpnUrl: vpnUrl.trim() || null,
              family,
              icon,
              note: note.trim(),
            });
            onClose();
          }}
        />
      </div>
    </ModalSheet>
  );
}
