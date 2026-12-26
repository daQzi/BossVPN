import type { ReactNode } from "react";
import {
  Activity,
  AlignLeft,
  AlertCircle,
  ArrowUpRight,
  BarChart3,
  Box,
  Code2,
  FileText,
  GitBranch,
  Globe,
  LayoutGrid,
  MessageSquare,
  Server,
  Star,
  Terminal,
  Wrench,
  Zap,
} from "lucide-react";
import type { JewelFamily, MainTab } from "../types";

export function familyGradient(family: string): string {
  switch (family) {
    case "teal":
      return "linear-gradient(180deg, var(--jf-teal), var(--jf-teal-deep))";
    case "plum":
      return "linear-gradient(180deg, var(--jf-plum), var(--jf-plum-deep))";
    case "navy":
      return "linear-gradient(180deg, var(--jf-navy), var(--jf-navy-deep))";
    case "amber":
      return "linear-gradient(180deg, var(--jf-amber), var(--jf-amber-deep))";
    default:
      return "linear-gradient(180deg, var(--jf-violet), var(--jf-violet-deep))";
  }
}

export function LinkIcon({ name, size = 18, color }: { name: string; size?: number; color?: string }) {
  const props = { size, strokeWidth: 1.8, color };
  switch (name) {
    case "globe":
      return <Globe {...props} />;
    case "chevron.left.forwardslash.chevron.right":
      return <Code2 {...props} />;
    case "cube.box":
      return <Box {...props} />;
    case "server.rack":
      return <Server {...props} />;
    case "terminal":
      return <Terminal {...props} />;
    case "doc.text":
      return <FileText {...props} />;
    case "bubble.left":
      return <MessageSquare {...props} />;
    case "chart.bar":
      return <BarChart3 {...props} />;
    case "bolt":
      return <Zap {...props} />;
    case "wrench":
      return <Wrench {...props} />;
    case "star":
      return <Star {...props} />;
    default:
      return <ArrowUpRight {...props} />;
  }
}

export function JewelEtchSvg({ family }: { family: string }) {
  if (family === "amber") return null;

  return (
    <svg
      viewBox="0 0 200 200"
      preserveAspectRatio="xMidYMid slice"
      style={{
        position: "absolute",
        inset: 0,
        width: "100%",
        height: "100%",
        pointerEvents: "none",
      }}
    >
      {family === "teal" && (
        <g fill="none" stroke="rgba(255,255,255,0.15)" strokeWidth="1.2">
          <polygon points="100,6 184,54 184,146 100,194 16,146 16,54" transform="rotate(11 100 100)" />
          <polygon points="100,26 170,76 144,160 56,160 30,76" transform="rotate(32 100 100)" />
          <polygon points="100,38 154,68 154,132 100,162 46,132 46,68" transform="rotate(52 100 100)" />
          <polygon points="100,56 144,100 100,144 56,100" transform="rotate(18 100 100)" />
        </g>
      )}
      {family === "violet" && (
        <g fill="none" stroke="rgba(255,255,255,0.15)" strokeWidth="1.2">
          {[28, 56, 84, 112, 140, 168, 196].map((r) => (
            <circle key={r} cx="100" cy="188" r={r} />
          ))}
        </g>
      )}
      {family === "plum" && (
        <g stroke="rgba(255,255,255,0.15)" strokeWidth="1.3">
          {[20, 42, 64, 86, 108, 130, 152, 174].map((y, idx) => (
            <g key={y}>
              <line x1={(idx % 3) * 14} y1={y} x2={(idx % 3) * 14 + 62} y2={y} />
              <line x1={(idx % 3) * 14 + 78} y1={y} x2={(idx % 3) * 14 + 132} y2={y} />
              <line x1={(idx % 3) * 14 + 148} y1={y} x2={200} y2={y} />
            </g>
          ))}
        </g>
      )}
      {family === "navy" && (
        <g fill="rgba(255,255,255,0.15)">
          {Array.from({ length: 8 }).map((_, row) =>
            Array.from({ length: 8 }).map((__, col) => (
              <circle key={`${row}-${col}`} cx={14 + col * 24} cy={14 + row * 24} r="1.6" />
            ))
          )}
        </g>
      )}
    </svg>
  );
}

export function FacetTile({
  family,
  title,
  subtitle,
  badge,
  onClick,
}: {
  family: JewelFamily;
  title: string;
  subtitle: string;
  badge?: string;
  onClick: () => void;
}) {
  return (
    <button
      onClick={onClick}
      className="jf-press"
      style={{
        position: "relative",
        width: "100%",
        height: 142,
        border: "none",
        borderRadius: "var(--jf-radius-tile)",
        background: familyGradient(family),
        overflow: "hidden",
        display: "flex",
        flexDirection: "column",
        alignItems: "center",
        justifyContent: "center",
        padding: "16px",
        color: "var(--jf-ink)",
      }}
    >
      <JewelEtchSvg family={family} />
      {badge && (
        <span
          style={{
            position: "absolute",
            top: 14,
            right: 16,
            padding: "3px 10px",
            borderRadius: 999,
            background: "var(--jf-on-jewel-chip)",
            fontSize: 11.5,
            fontWeight: 600,
            color: "var(--jf-ink)",
          }}
        >
          {badge}
        </span>
      )}
      <span
        style={{
          position: "relative",
          fontFamily: "var(--jf-font-serif)",
          fontSize: 24,
          fontWeight: 700,
          letterSpacing: "-0.4px",
          marginBottom: 10,
        }}
      >
        {title}
      </span>
      <span
        style={{
          position: "relative",
          fontSize: 13.5,
          color: "var(--jf-on-jewel-caption)",
        }}
      >
        {subtitle}
      </span>
    </button>
  );
}

export function RecentChip({
  family,
  icon,
  label,
  modeBadge,
  dimmed,
  onClick,
  onContextMenu,
}: {
  family: string;
  icon: string;
  label: string;
  modeBadge?: string;
  dimmed?: boolean;
  onClick: () => void;
  onContextMenu?: (e: React.MouseEvent) => void;
}) {
  return (
    <button
      onClick={onClick}
      onContextMenu={onContextMenu}
      className="jf-press"
      style={{
        position: "relative",
        flexShrink: 0,
        width: 100,
        height: 106,
        border: "none",
        borderRadius: "var(--jf-radius-chip)",
        background: familyGradient(family),
        overflow: "hidden",
        display: "flex",
        flexDirection: "column",
        alignItems: "center",
        justifyContent: "space-between",
        padding: "14px 8px 10px",
        opacity: dimmed ? 0.5 : 1,
      }}
    >
      <JewelEtchSvg family={family} />
      {modeBadge && (
        <span
          style={{
            position: "absolute",
            top: 7,
            right: 7,
            padding: "2px 6px",
            borderRadius: 999,
            background: "var(--jf-on-jewel-chip)",
            fontSize: 9.5,
            fontWeight: 700,
            color: "var(--jf-ink)",
          }}
        >
          {modeBadge}
        </span>
      )}
      <div style={{ position: "relative", marginTop: modeBadge ? 10 : 4 }}>
        <LinkIcon
          name={icon}
          size={20}
          color={family === "amber" ? "var(--jf-amber-gold)" : "#FFFFFF"}
        />
      </div>
      <span
        style={{
          position: "relative",
          fontSize: 12.5,
          fontWeight: 700,
          color: "var(--jf-ink)",
          lineHeight: 1.15,
          textAlign: "center",
          display: "-webkit-box",
          WebkitLineClamp: 2,
          WebkitBoxOrient: "vertical",
          overflow: "hidden",
        }}
      >
        {label}
      </span>
    </button>
  );
}

export function JewelSwatch({
  family,
  size = 44,
  children,
}: {
  family: string;
  size?: number;
  children?: ReactNode;
}) {
  const radius = Math.min(14, Math.round(size * 0.28));
  return (
    <div
      style={{
        position: "relative",
        width: size,
        height: size,
        borderRadius: radius,
        background: familyGradient(family),
        overflow: "hidden",
        flexShrink: 0,
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
        color: family === "amber" ? "var(--jf-amber-gold)" : "#FFFFFF",
      }}
    >
      <JewelEtchSvg family={family} />
      <div style={{ position: "relative", display: "flex" }}>{children}</div>
    </div>
  );
}

export function JewelListRow({
  family,
  icon,
  title,
  subtitle,
  showDivider = true,
  trailing,
}: {
  family: string;
  icon?: ReactNode;
  title: string;
  subtitle: string;
  showDivider?: boolean;
  trailing?: ReactNode;
}) {
  return (
    <div>
      <div
        style={{
          display: "flex",
          alignItems: "center",
          gap: 14,
          minHeight: 68,
          padding: "8px 0",
        }}
      >
        <JewelSwatch family={family}>{icon}</JewelSwatch>
        <div style={{ flex: 1, minWidth: 0 }}>
          <div
            className="jf-row-title"
            style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}
          >
            {title}
          </div>
          <div
            className="jf-body jf-selectable"
            style={{
              overflow: "hidden",
              textOverflow: "ellipsis",
              whiteSpace: "nowrap",
              marginTop: 2,
            }}
          >
            {subtitle}
          </div>
        </div>
        {trailing && <div style={{ flexShrink: 0, display: "flex", alignItems: "center", gap: 10 }}>{trailing}</div>}
      </div>
      {showDivider && (
        <div
          style={{
            height: 1,
            background: "var(--jf-hairline)",
            marginLeft: 58,
          }}
        />
      )}
    </div>
  );
}

export function SelectorChip({
  title,
  selected = false,
  disabled = false,
  icon,
  onClick,
}: {
  title: string;
  selected?: boolean;
  disabled?: boolean;
  icon?: ReactNode;
  onClick: () => void;
}) {
  return (
    <button
      onClick={onClick}
      disabled={disabled}
      className="jf-press"
      style={{
        height: 36,
        padding: "0 15px",
        borderRadius: 9999,
        border: "none",
        background: selected ? "var(--jf-ink)" : "var(--jf-well)",
        color: selected ? "var(--jf-stage)" : "var(--jf-unselected-chip-text)",
        fontSize: 12.5,
        fontWeight: 600,
        display: "inline-flex",
        alignItems: "center",
        gap: 6,
        whiteSpace: "nowrap",
      }}
    >
      {icon}
      <span>{title}</span>
    </button>
  );
}

export function PrimaryPillButton({
  title,
  icon,
  disabled = false,
  loading = false,
  height = 48,
  onClick,
}: {
  title: string;
  icon?: ReactNode;
  disabled?: boolean;
  loading?: boolean;
  height?: number;
  onClick: () => void;
}) {
  return (
    <button
      onClick={onClick}
      disabled={disabled || loading}
      className="jf-press"
      style={{
        width: "100%",
        height,
        border: "none",
        borderRadius: 9999,
        background: "var(--jf-ink)",
        color: "var(--jf-stage)",
        fontSize: 15,
        fontWeight: 600,
        display: "inline-flex",
        alignItems: "center",
        justifyContent: "center",
        gap: 8,
      }}
    >
      {icon}
      <span>{loading ? "处理中…" : title}</span>
    </button>
  );
}

export function WellPillButton({
  title,
  destructive = false,
  disabled = false,
  height = 48,
  onClick,
}: {
  title: string;
  destructive?: boolean;
  disabled?: boolean;
  height?: number;
  onClick: () => void;
}) {
  return (
    <button
      onClick={onClick}
      disabled={disabled}
      className="jf-press"
      style={{
        width: "100%",
        height,
        border: "1px solid var(--jf-hairline)",
        borderRadius: 9999,
        background: "var(--jf-well)",
        color: "var(--jf-ink)",
        fontSize: 15,
        fontWeight: 600,
        display: "inline-flex",
        alignItems: "center",
        justifyContent: "center",
        gap: 8,
      }}
    >
      {destructive && <AlertCircle size={16} />}
      <span>{title}</span>
    </button>
  );
}

export function JewelPlate({ children, padding = 20 }: { children: ReactNode; padding?: number }) {
  return (
    <div
      style={{
        width: "100%",
        background: "var(--jf-raised)",
        borderRadius: "var(--jf-radius-card)",
        padding,
      }}
    >
      {children}
    </div>
  );
}

export function JewelSectionHeader({
  family,
  title,
  countText,
}: {
  family?: JewelFamily;
  title: string;
  countText?: string;
}) {
  return (
    <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
      {family && (
        <span
          style={{
            width: 8,
            height: 8,
            borderRadius: "50%",
            background: `var(--jf-${family})`,
            flexShrink: 0,
          }}
        />
      )}
      <span className="jf-section-title">{title}</span>
      <div style={{ flex: 1 }} />
      {countText && <span className="jf-meta">{countText}</span>}
    </div>
  );
}

export function HeroStatPair({
  leftValue,
  leftLabel,
  rightValue,
  rightLabel,
}: {
  leftValue: string | number;
  leftLabel: string;
  rightValue: string | number;
  rightLabel: string;
}) {
  return (
    <div style={{ display: "flex", alignItems: "center" }}>
      <div style={{ flex: 1 }}>
        <div className="jf-hero-figure">{leftValue}</div>
        <div className="jf-meta" style={{ marginTop: 4 }}>
          {leftLabel}
        </div>
      </div>
      <div style={{ width: 1, height: 52, background: "var(--jf-hairline)", margin: "0 24px" }} />
      <div style={{ flex: 1 }}>
        <div className="jf-hero-figure">{rightValue}</div>
        <div className="jf-meta" style={{ marginTop: 4 }}>
          {rightLabel}
        </div>
      </div>
    </div>
  );
}

export function JewelEmptyState({ title, subtitle }: { title: string; subtitle?: string }) {
  return (
    <div
      style={{
        width: "100%",
        padding: "32px 20px",
        borderRadius: "var(--jf-radius-tile)",
        border: "1.5px solid var(--jf-well)",
        textAlign: "center",
      }}
    >
      <div className="jf-section-title" style={{ opacity: 0.78 }}>
        {title}
      </div>
      {subtitle && (
        <div className="jf-body" style={{ color: "var(--jf-tertiary)", marginTop: 6 }}>
          {subtitle}
        </div>
      )}
    </div>
  );
}

export function JewelSwitch({ checked, onChange }: { checked: boolean; onChange: (v: boolean) => void }) {
  return (
    <button
      role="switch"
      aria-checked={checked}
      onClick={() => onChange(!checked)}
      className={`jf-switch ${checked ? "on" : ""}`}
    >
      <span className="jf-switch-knob" />
    </button>
  );
}

export function FloatingTabBar({
  selection,
  onSelect,
  uncoveredCount,
}: {
  selection: MainTab;
  onSelect: (t: MainTab) => void;
  uncoveredCount: number;
}) {
  const tabs: { id: MainTab; label: string; icon: ReactNode }[] = [
    { id: "overview", label: "概览", icon: <LayoutGrid size={18} /> },
    { id: "routes", label: "分流网段", icon: <GitBranch size={18} /> },
    { id: "services", label: "节点域名", icon: <Globe size={18} /> },
    { id: "logs", label: "日志", icon: <AlignLeft size={18} /> },
    { id: "doctor", label: "诊断", icon: <Activity size={18} /> },
  ];

  return (
    <div
      style={{
        position: "fixed",
        left: 20,
        right: 20,
        bottom: 14,
        height: 62,
        padding: "0 12px",
        borderRadius: "var(--jf-radius-card)",
        background: "var(--jf-raised)",
        border: "1px solid var(--jf-hairline)",
        display: "flex",
        alignItems: "center",
        zIndex: 20,
      }}
    >
      {tabs.map((tab) => {
        const active = selection === tab.id;
        return (
          <button
            key={tab.id}
            onClick={() => onSelect(tab.id)}
            style={{
              flex: 1,
              height: 50,
              border: "none",
              background: "transparent",
              color: active ? "var(--jf-ink)" : "var(--jf-tertiary)",
              display: "flex",
              flexDirection: "column",
              alignItems: "center",
              justifyContent: "center",
              gap: 3,
              cursor: "pointer",
              position: "relative",
            }}
          >
            <div style={{ position: "relative", display: "flex" }}>
              {tab.icon}
              {tab.id === "routes" && uncoveredCount > 0 && (
                <span
                  style={{
                    position: "absolute",
                    top: -5,
                    right: -11,
                    padding: "1px 5px",
                    borderRadius: 999,
                    background: "var(--jf-ink)",
                    color: "var(--jf-stage)",
                    fontSize: 9.5,
                    fontWeight: 700,
                  }}
                >
                  {uncoveredCount}
                </span>
              )}
            </div>
            <span style={{ fontSize: 11, fontWeight: active ? 600 : 500 }}>{tab.label}</span>
          </button>
        );
      })}
    </div>
  );
}

export function ModalSheet({
  title,
  onClose,
  width = 520,
  children,
}: {
  title: string;
  onClose: () => void;
  width?: number;
  children: ReactNode;
}) {
  return (
    <div
      onClick={onClose}
      style={{
        position: "fixed",
        inset: 0,
        background: "rgba(0,0,0,0.68)",
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
        zIndex: 50,
        padding: 24,
      }}
    >
      <div
        onClick={(e) => e.stopPropagation()}
        style={{
          width: "100%",
          maxWidth: width,
          maxHeight: "88vh",
          overflowY: "auto",
          background: "var(--jf-stage)",
          border: "1px solid var(--jf-hairline)",
          borderRadius: "var(--jf-radius-card)",
          padding: 24,
          display: "flex",
          flexDirection: "column",
          gap: 14,
        }}
      >
        <div className="jf-section-title">{title}</div>
        {children}
      </div>
    </div>
  );
}
