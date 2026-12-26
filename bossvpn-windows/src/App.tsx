import { useCallback, useEffect, useRef, useState } from "react";
import { AlertCircle, Check } from "lucide-react";
import { api } from "./api";
import { FloatingTabBar } from "./components/JewelComponents";
import {
  EMPTY_CONFIG,
  OFFLINE_SNAPSHOT,
  type AppConfig,
  type DoctorReport,
  type LogEntry,
  type MainTab,
  type RuntimeSnapshot,
  type ServicesSubTab,
} from "./types";
import { DoctorView } from "./views/DoctorView";
import { LogsView } from "./views/LogsView";
import { OverviewView } from "./views/OverviewView";
import { ServicesView } from "./views/ServicesView";
import { VpnRoutesView } from "./views/VpnRoutesView";

interface ToastState {
  message: string;
  isError: boolean;
}

export function App() {
  const [online, setOnline] = useState(false);
  const [snapshot, setSnapshot] = useState<RuntimeSnapshot>(OFFLINE_SNAPSHOT);
  const [config, setConfig] = useState<AppConfig>(EMPTY_CONFIG);
  const [logs, setLogs] = useState<LogEntry[]>([]);
  const [doctorReport, setDoctorReport] = useState<DoctorReport | null>(null);
  const [flclashRules, setFlclashRules] = useState("");
  const [selectedTab, setSelectedTab] = useState<MainTab>("overview");
  const [servicesSubTab, setServicesSubTab] = useState<ServicesSubTab>("endpoints");
  const [isBusy, setIsBusy] = useState(false);
  const [isInstalling, setIsInstalling] = useState(false);
  const [toast, setToast] = useState<ToastState | null>(null);

  const toastTimerRef = useRef<number | null>(null);

  const showToast = useCallback((message: string, isError = false) => {
    setToast({ message, isError });
    if (toastTimerRef.current !== null) {
      window.clearTimeout(toastTimerRef.current);
    }
    toastTimerRef.current = window.setTimeout(() => {
      setToast(null);
      toastTimerRef.current = null;
    }, isError ? 4200 : 2400);
  }, []);

  const refreshLogs = useCallback(async () => {
    try {
      const entries = await api.getRecentLogs(300);
      setLogs(entries);
    } catch {
      // Ignore while daemon is offline.
    }
  }, []);

  const refreshDoctor = useCallback(async () => {
    try {
      const [report, rules] = await Promise.all([api.runDoctor(), api.getFlClashRules()]);
      setDoctorReport(report);
      setFlclashRules(rules);
    } catch (err) {
      showToast(`诊断执行失败：${String(err)}`, true);
    }
  }, [showToast]);

  const refreshAll = useCallback(async () => {
    try {
      const [snap, cfg] = await Promise.all([api.getState(), api.getConfig()]);
      setSnapshot(snap);
      setConfig(cfg);
      setOnline(true);
      const [entries, rules] = await Promise.all([
        api.getRecentLogs(300).catch(() => [] as LogEntry[]),
        api.getFlClashRules().catch(() => ""),
      ]);
      setLogs(entries);
      if (rules) setFlclashRules(rules);
    } catch {
      setOnline(false);
      setSnapshot(OFFLINE_SNAPSHOT);
    }
  }, []);

  useEffect(() => {
    void refreshAll();

    let disposed = false;
    const unlisteners: Array<() => void> = [];

    const register = async () => {
      const fns = await Promise.all([
        api.onOnline((isOnline) => {
          setOnline(isOnline);
          if (isOnline) {
            void refreshAll();
          } else {
            setSnapshot(OFFLINE_SNAPSHOT);
          }
        }),
        api.onState((snap) => {
          setSnapshot(snap);
          setOnline(true);
        }),
        api.onTraffic((traffic) => {
          setSnapshot((prev) => ({
            ...prev,
            bytesIn: traffic.bytesIn,
            bytesOut: traffic.bytesOut,
            rateInBps: traffic.rateInBps,
            rateOutBps: traffic.rateOutBps,
          }));
        }),
        api.onLog((entry) => {
          setLogs((prev) => {
            const next = [...prev, entry];
            return next.length > 600 ? next.slice(next.length - 600) : next;
          });
        }),
        api.onConfigReloaded(() => {
          void api
            .getConfig()
            .then((cfg) => setConfig(cfg))
            .catch(() => {});
          void api
            .getFlClashRules()
            .then((rules) => setFlclashRules(rules))
            .catch(() => {});
        }),
        api.onTrayError((msg) => {
          setSelectedTab("overview");
          showToast(msg, true);
        }),
      ]);
      if (disposed) {
        fns.forEach((fn) => fn());
      } else {
        unlisteners.push(...fns);
      }
    };

    void register();

    return () => {
      disposed = true;
      unlisteners.forEach((fn) => fn());
      if (toastTimerRef.current !== null) {
        window.clearTimeout(toastTimerRef.current);
      }
    };
  }, [refreshAll, showToast]);

  useEffect(() => {
    if (selectedTab === "doctor" && online && !doctorReport) {
      void refreshDoctor();
    }
  }, [selectedTab, online, doctorReport, refreshDoctor]);

  const handleSaveConfig = useCallback(
    async (nextCfg: AppConfig): Promise<boolean> => {
      setIsBusy(true);
      try {
        const snap = await api.saveConfig(nextCfg);
        setConfig(nextCfg);
        setSnapshot(snap);
        setOnline(true);
        void api
          .getFlClashRules()
          .then((rules) => setFlclashRules(rules))
          .catch(() => {});
        showToast("配置已保存并热生效");
        return true;
      } catch (err) {
        showToast(`保存失败：${String(err)}`, true);
        return false;
      } finally {
        setIsBusy(false);
      }
    },
    [showToast]
  );

  const handleConnect = useCallback(async () => {
    setIsBusy(true);
    try {
      const snap = await api.connectVpn();
      setSnapshot(snap);
      setOnline(true);
      showToast("正在连接公司 VPN…");
    } catch (err) {
      const msg = String(err);
      if (msg.includes("凭据") || msg.includes("密码") || msg.includes(".ovpn")) {
        setSelectedTab("overview");
      }
      showToast(msg, true);
    } finally {
      setIsBusy(false);
    }
  }, [showToast]);

  const handleDisconnect = useCallback(async () => {
    setIsBusy(true);
    try {
      const snap = await api.disconnectVpn();
      setSnapshot(snap);
      showToast("已断开 VPN 并切回本地线路");
    } catch (err) {
      showToast(`断开失败：${String(err)}`, true);
    } finally {
      setIsBusy(false);
    }
  }, [showToast]);

  const handleImportOvpn = useCallback(
    async (content: string, name: string | null, username: string | null) => {
      setIsBusy(true);
      try {
        const profileId = config.vpn.activeProfileId || "company-ovpn";
        const snap = await api.importOvpn(profileId, name, content, username);
        setSnapshot(snap);
        const cfg = await api.getConfig();
        setConfig(cfg);
        setOnline(true);
        showToast("已导入 .ovpn 配置");
      } catch (err) {
        showToast(`导入失败：${String(err)}`, true);
      } finally {
        setIsBusy(false);
      }
    },
    [config.vpn.activeProfileId, showToast]
  );

  const handleAddRoute = useCallback(
    async (cidr: string, note: string) => {
      setIsBusy(true);
      try {
        const snap = await api.addVpnRoute(
          config.vpn.activeProfileId || null,
          cidr,
          note || null
        );
        setSnapshot(snap);
        const cfg = await api.getConfig();
        setConfig(cfg);
        showToast(`已添加网段 ${cidr}`);
      } catch (err) {
        showToast(`添加网段失败：${String(err)}`, true);
      } finally {
        setIsBusy(false);
      }
    },
    [config.vpn.activeProfileId, showToast]
  );

  const handleInstallService = useCallback(async () => {
    setIsInstalling(true);
    try {
      await api.installServiceUac();
      showToast("已发起管理员授权，正在等待服务启动…");

      let connected = false;
      for (let i = 0; i < 16; i++) {
        await new Promise((resolve) => window.setTimeout(resolve, 500));
        try {
          const snap = await api.getState();
          setSnapshot(snap);
          setOnline(true);
          connected = true;
          break;
        } catch {
          // Keep polling until the Windows service accepts Named Pipe connections.
        }
      }

      if (connected) {
        await refreshAll();
        showToast("BossVPN 守护服务已就绪");
      } else {
        showToast("服务安装已触发，若尚未就绪请稍后点右上角刷新", true);
      }
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setIsInstalling(false);
    }
  }, [refreshAll, showToast]);

  const handleOpenServicesSubTab = useCallback((subTab: ServicesSubTab) => {
    setServicesSubTab(subTab);
    setSelectedTab("services");
  }, []);

  return (
    <div style={{ position: "relative", width: "100%", height: "100%", background: "var(--jf-stage)" }}>
      <main className="jf-scroll-shell">
        {selectedTab === "overview" && (
          <OverviewView
            online={online}
            snapshot={snapshot}
            config={config}
            isBusy={isBusy}
            isInstalling={isInstalling}
            onConnect={() => void handleConnect()}
            onDisconnect={() => void handleDisconnect()}
            onSaveConfig={handleSaveConfig}
            onImportOvpn={handleImportOvpn}
            onInstallService={() => void handleInstallService()}
            onRefresh={() => void refreshAll()}
            onOpenTab={setSelectedTab}
            onOpenServicesSubTab={handleOpenServicesSubTab}
            onToast={showToast}
          />
        )}

        {selectedTab === "routes" && (
          <VpnRoutesView
            snapshot={snapshot}
            config={config}
            onAddRoute={handleAddRoute}
            onSaveConfig={handleSaveConfig}
          />
        )}

        {selectedTab === "services" && (
          <ServicesView
            online={online}
            snapshot={snapshot}
            config={config}
            subTab={servicesSubTab}
            onSubTabChange={setServicesSubTab}
            onSaveConfig={handleSaveConfig}
            onToast={showToast}
          />
        )}

        {selectedTab === "logs" && (
          <LogsView
            logs={logs}
            onRefresh={() => void refreshLogs()}
            onToast={(msg) => showToast(msg)}
          />
        )}

        {selectedTab === "doctor" && (
          <DoctorView
            online={online}
            report={doctorReport}
            flclashRules={flclashRules}
            isInstalling={isInstalling}
            onRunDoctor={() => void refreshDoctor()}
            onInstallService={() => void handleInstallService()}
            onToast={showToast}
          />
        )}
      </main>

      {toast && (
        <div
          style={{
            position: "fixed",
            left: "50%",
            bottom: 88,
            transform: "translateX(-50%)",
            maxWidth: "calc(100% - 48px)",
            padding: "10px 18px",
            borderRadius: 9999,
            background: "var(--jf-ink)",
            color: "var(--jf-stage)",
            fontSize: 13.5,
            fontWeight: 600,
            display: "inline-flex",
            alignItems: "center",
            gap: 8,
            zIndex: 40,
            pointerEvents: "none",
          }}
        >
          {toast.isError ? <AlertCircle size={15} /> : <Check size={15} />}
          <span
            style={{
              overflow: "hidden",
              textOverflow: "ellipsis",
              whiteSpace: "nowrap",
            }}
          >
            {toast.message}
          </span>
        </div>
      )}

      <FloatingTabBar
        selection={selectedTab}
        onSelect={setSelectedTab}
        uncoveredCount={snapshot.uncoveredTargets.length}
      />
    </div>
  );
}
