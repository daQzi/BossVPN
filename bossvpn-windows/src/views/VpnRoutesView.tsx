import { useState } from "react";
import { AlertTriangle, Network, Plus, Trash2 } from "lucide-react";
import { activeProfile, type AppConfig, type RuntimeSnapshot } from "../types";
import {
  HeroStatPair,
  JewelEmptyState,
  JewelListRow,
  JewelPlate,
  JewelSectionHeader,
  JewelSwitch,
  SelectorChip,
} from "../components/JewelComponents";

export function VpnRoutesView({
  snapshot,
  config,
  onAddRoute,
  onSaveConfig,
}: {
  snapshot: RuntimeSnapshot;
  config: AppConfig;
  onAddRoute: (cidr: string, note: string) => Promise<void>;
  onSaveConfig: (cfg: AppConfig) => Promise<boolean>;
}) {
  const [newCidr, setNewCidr] = useState("");
  const [newNote, setNewNote] = useState("");
  const profile = activeProfile(config);
  const custom = profile?.customRoutes ?? [];

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 22 }}>
      <div>
        <div className="jf-page-title">分流网段</div>
        <div className="jf-body" style={{ marginTop: 4 }}>
          自定义网段无需修改原始 .ovpn，已连接 VPN 时直接热下发至隧道网卡。
        </div>
      </div>

      <HeroStatPair
        leftValue={snapshot.effectiveVpnRoutes.length}
        leftLabel="生效网段"
        rightValue={snapshot.uncoveredTargets.length}
        rightLabel="未覆盖 IP"
      />

      {snapshot.uncoveredTargets.length > 0 && (
        <JewelPlate>
          <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
            <JewelSectionHeader
              family="amber"
              title="待补齐的内网地址"
              countText={`${snapshot.uncoveredTargets.length} 项`}
            />
            {snapshot.uncoveredTargets.map((t, idx) => (
              <JewelListRow
                key={`${t.ip}-${t.sourceLabel}`}
                family="amber"
                icon={<AlertTriangle size={18} />}
                title={t.ip}
                subtitle={t.sourceLabel}
                showDivider={idx < snapshot.uncoveredTargets.length - 1}
                trailing={
                  <>
                    <SelectorChip
                      title={`加入 ${t.suggestedCidr24}`}
                      selected
                      onClick={() => onAddRoute(t.suggestedCidr24, `自动补齐: ${t.sourceLabel}`)}
                    />
                    <SelectorChip
                      title="加入 /32"
                      onClick={() => onAddRoute(t.suggestedCidr32, `自动补齐: ${t.sourceLabel}`)}
                    />
                  </>
                }
              />
            ))}
          </div>
        </JewelPlate>
      )}

      <JewelPlate>
        <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
          <JewelSectionHeader family="navy" title="自定义分流网段" countText={`${custom.length} 条`} />
          <div style={{ display: "flex", gap: 10 }}>
            <input
              className="jf-input mono"
              placeholder="CIDR，例如 10.10.88.0/24"
              value={newCidr}
              onChange={(e) => setNewCidr(e.target.value)}
            />
            <input
              className="jf-input"
              style={{ maxWidth: 220 }}
              placeholder="备注（可选）"
              value={newNote}
              onChange={(e) => setNewNote(e.target.value)}
            />
            <SelectorChip
              title="添加网段"
              icon={<Plus size={13} />}
              selected
              onClick={async () => {
                if (!newCidr.trim()) return;
                await onAddRoute(newCidr.trim(), newNote.trim());
                setNewCidr("");
                setNewNote("");
              }}
            />
          </div>

          {custom.length === 0 ? (
            <JewelEmptyState title="暂无自定义网段" subtitle="上方输入 CIDR 即可热添加到当前隧道。" />
          ) : (
            <div>
              {custom.map((entry, idx) => (
                <JewelListRow
                  key={entry.cidr}
                  family="navy"
                  icon={<Network size={18} />}
                  title={entry.cidr}
                  subtitle={entry.note || "自定义分流"}
                  showDivider={idx < custom.length - 1}
                  trailing={
                    <>
                      <JewelSwitch
                        checked={entry.enabled}
                        onChange={(val) => {
                          const updated: AppConfig = structuredClone(config);
                          const p = updated.vpn.profiles.find((x) => x.id === updated.vpn.activeProfileId);
                          if (p && p.customRoutes[idx]) {
                            p.customRoutes[idx].enabled = val;
                            onSaveConfig(updated);
                          }
                        }}
                      />
                      <button
                        onClick={() => {
                          const updated: AppConfig = structuredClone(config);
                          const p = updated.vpn.profiles.find((x) => x.id === updated.vpn.activeProfileId);
                          if (p) {
                            p.customRoutes = p.customRoutes.filter((r) => r.cidr !== entry.cidr);
                            onSaveConfig(updated);
                          }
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
      </JewelPlate>

      <JewelPlate>
        <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between" }}>
            <JewelSectionHeader title=".ovpn 原生网段" countText={`${snapshot.ovpnRoutes.length} 条`} />
            <JewelSwitch
              checked={profile?.keepOvpnRoutes ?? true}
              onChange={(val) => {
                const updated: AppConfig = structuredClone(config);
                const p = updated.vpn.profiles.find((x) => x.id === updated.vpn.activeProfileId);
                if (p) {
                  p.keepOvpnRoutes = val;
                  onSaveConfig(updated);
                }
              }}
            />
          </div>

          {snapshot.ovpnRoutes.length === 0 ? (
            <div className="jf-body" style={{ color: "var(--jf-tertiary)" }}>
              未检测到 .ovpn 内置 route 指令。
            </div>
          ) : (
            <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(165px, 1fr))", gap: 8 }}>
              {snapshot.ovpnRoutes.map((route) => (
                <div
                  key={route}
                  className="jf-mono jf-selectable"
                  style={{
                    background: "var(--jf-well)",
                    borderRadius: "var(--jf-radius-field)",
                    padding: "8px 12px",
                    color: "var(--jf-secondary)",
                  }}
                >
                  {route}
                </div>
              ))}
            </div>
          )}
        </div>
      </JewelPlate>
    </div>
  );
}
