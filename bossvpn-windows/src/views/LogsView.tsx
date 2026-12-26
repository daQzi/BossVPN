import { useEffect, useRef, useState } from "react";
import { AlertCircle, Copy, RefreshCw } from "lucide-react";
import type { LogEntry } from "../types";
import { JewelEmptyState, JewelPlate, SelectorChip } from "../components/JewelComponents";

export function LogsView({
  logs,
  onRefresh,
  onToast,
}: {
  logs: LogEntry[];
  onRefresh: () => void;
  onToast: (msg: string) => void;
}) {
  const [channel, setChannel] = useState<"all" | "daemon" | "openvpn">("all");
  const [search, setSearch] = useState("");
  const endRef = useRef<HTMLDivElement | null>(null);

  const filtered = logs.filter((entry) => {
    const matchChannel = channel === "all" || entry.source === channel;
    const matchSearch = !search.trim() || entry.line.toLowerCase().includes(search.toLowerCase());
    return matchChannel && matchSearch;
  });

  useEffect(() => {
    endRef.current?.scrollIntoView({ behavior: "smooth" });
  }, [filtered.length]);

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 18 }}>
      <div style={{ display: "flex", alignItems: "flex-end" }}>
        <div>
          <div className="jf-page-title">实时日志</div>
          <div className="jf-body" style={{ marginTop: 4, fontVariantNumeric: "tabular-nums" }}>
            共 {filtered.length} 条记录
          </div>
        </div>
        <div style={{ flex: 1 }} />
        <div style={{ display: "flex", gap: 8 }}>
          <SelectorChip
            title="复制全部"
            icon={<Copy size={13} />}
            onClick={() => {
              const dump = filtered
                .map((e) => `[${e.ts}] [${e.source}/${e.level}] ${e.line}`)
                .join("\n");
              navigator.clipboard.writeText(dump);
              onToast("已复制日志");
            }}
          />
          <SelectorChip title="刷新" icon={<RefreshCw size={13} />} selected onClick={onRefresh} />
        </div>
      </div>

      <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
        <SelectorChip title="全部" selected={channel === "all"} onClick={() => setChannel("all")} />
        <SelectorChip title="Daemon" selected={channel === "daemon"} onClick={() => setChannel("daemon")} />
        <SelectorChip title="OpenVPN" selected={channel === "openvpn"} onClick={() => setChannel("openvpn")} />
        <div style={{ flex: 1 }} />
        <input
          className="jf-input"
          style={{ width: 240 }}
          placeholder="关键字过滤"
          value={search}
          onChange={(e) => setSearch(e.target.value)}
        />
      </div>

      <JewelPlate padding={16}>
        {filtered.length === 0 ? (
          <JewelEmptyState title="暂无日志" subtitle="连接 VPN 或执行操作后，事件将实时显示在此。" />
        ) : (
          <div style={{ maxHeight: "56vh", overflowY: "auto", display: "flex", flexDirection: "column", gap: 6 }}>
            {filtered.map((entry, i) => {
              const isErr = entry.level === "error";
              return (
                <div
                  key={`${entry.ts}-${i}`}
                  className="jf-mono jf-selectable"
                  style={{ display: "flex", gap: 10, alignItems: "flex-start" }}
                >
                  <span style={{ color: "var(--jf-tertiary)", width: 146, flexShrink: 0 }}>{entry.ts}</span>
                  <span
                    style={{
                      width: 80,
                      flexShrink: 0,
                      display: "inline-flex",
                      alignItems: "center",
                      gap: 4,
                      color: isErr ? "var(--jf-ink)" : "var(--jf-secondary)",
                    }}
                  >
                    {isErr && <AlertCircle size={12} />}
                    {entry.source.toUpperCase()}
                  </span>
                  <span style={{ color: isErr ? "var(--jf-ink)" : "var(--jf-secondary)", wordBreak: "break-word" }}>
                    {entry.line}
                  </span>
                </div>
              );
            })}
            <div ref={endRef} />
          </div>
        )}
      </JewelPlate>
    </div>
  );
}
