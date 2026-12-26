import { AlertCircle, Check, Copy, FolderOpen, RefreshCw, Wrench } from "lucide-react";
import { api } from "../api";
import type { DoctorReport } from "../types";
import {
  HeroStatPair,
  JewelListRow,
  JewelPlate,
  JewelSectionHeader,
  SelectorChip,
} from "../components/JewelComponents";

const MAVEN_SETTINGS_XML = `<mirrors>
  <mirror>
    <id>company-nexus</id>
    <mirrorOf>*</mirrorOf>
    <url>https://nexus.example.internal/repository/maven-public/</url>
  </mirror>
</mirrors>`;

export function DoctorView({
  online,
  report,
  flclashRules,
  isInstalling,
  onRunDoctor,
  onInstallService,
  onToast,
}: {
  online: boolean;
  report: DoctorReport | null;
  flclashRules: string;
  isInstalling: boolean;
  onRunDoctor: () => void;
  onInstallService: () => void;
  onToast: (msg: string, isError?: boolean) => void;
}) {
  const passCount = report?.checks.filter((c) => c.status === "pass").length ?? 0;
  const issueCount = report?.checks.filter((c) => c.status !== "pass").length ?? 0;

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 22 }}>
      <div style={{ display: "flex", alignItems: "flex-end" }}>
        <div>
          <div className="jf-page-title">系统诊断</div>
          <div className="jf-body" style={{ marginTop: 4 }}>
            {report ? `上次检测 · ${report.generatedAt}` : "检测端口、Hosts、根证书、OpenVPN 与路由冲突"}
          </div>
        </div>
        <div style={{ flex: 1 }} />
        <div style={{ display: "flex", gap: 8 }}>
          <SelectorChip
            title={isInstalling ? "安装中…" : "安装 / 重装服务"}
            icon={<Wrench size={13} />}
            disabled={isInstalling}
            onClick={onInstallService}
          />
          <SelectorChip title="重新检测" icon={<RefreshCw size={13} />} selected onClick={onRunDoctor} />
        </div>
      </div>

      {report && (
        <HeroStatPair
          leftValue={passCount}
          leftLabel="通过项"
          rightValue={issueCount}
          rightLabel="待处理"
        />
      )}

      {!online ? (
        <JewelPlate>
          <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
            <JewelSectionHeader family="amber" title="Windows 服务尚未安装" />
            <div className="jf-body">
              点击右上角「安装 / 重装服务」确认一次 UAC 管理员授权，即可自动完成后台服务与内置 OpenVPN/WinTUN 安装。
            </div>
            <pre className="jf-code-box">
              {`# 或以管理员身份在 PowerShell 执行：\n"C:\\Program Files\\BossVPN\\bossvpn.exe" install-daemon`}
            </pre>
          </div>
        </JewelPlate>
      ) : (
        report && (
          <div>
            {report.checks.map((check, idx) => {
              const isPass = check.status === "pass";
              return (
                <JewelListRow
                  key={check.id}
                  family={isPass ? "navy" : "amber"}
                  icon={isPass ? <Check size={17} /> : <AlertCircle size={17} />}
                  title={check.title}
                  subtitle={check.fixHint ? `${check.detail} · 建议：${check.fixHint}` : check.detail}
                  showDivider={idx < report.checks.length - 1}
                  trailing={
                    <span
                      className="jf-caption"
                      style={{
                        fontWeight: 600,
                        color: isPass ? "var(--jf-secondary)" : "var(--jf-amber-gold)",
                      }}
                    >
                      {isPass ? "正常" : check.status === "warn" ? "注意" : "异常"}
                    </span>
                  }
                />
              );
            })}
          </div>
        )
      )}

      <JewelPlate>
        <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
          <JewelSectionHeader family="violet" title="Maven settings.xml 与 Git 指引" />
          <div className="jf-body">
            统一使用团队规则域名（导入规则 JSON 后自动生效），Git 仓库直接使用 https://gitlab.example.internal/...，无需配置代理。Maven 镜像 XML 示例：
          </div>
          <pre className="jf-code-box">{MAVEN_SETTINGS_XML}</pre>
          <div style={{ display: "flex", gap: 10 }}>
            <SelectorChip
              title="复制 Maven XML"
              icon={<Copy size={13} />}
              selected
              onClick={() => {
                navigator.clipboard.writeText(MAVEN_SETTINGS_XML);
                onToast("已复制 Maven mirror XML");
              }}
            />
            <SelectorChip
              title="打开 %USERPROFILE%\\.m2\\settings.xml"
              icon={<FolderOpen size={13} />}
              onClick={async () => {
                try {
                  const msg = await api.openMavenSettings();
                  onToast(msg);
                } catch (e) {
                  onToast(String(e), true);
                }
              }}
            />
          </div>
        </div>
      </JewelPlate>

      {flclashRules && (
        <JewelPlate>
          <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between" }}>
              <JewelSectionHeader family="teal" title="FlClash / Mihomo 直连规则" />
              <SelectorChip
                title="复制 YAML"
                icon={<Copy size={13} />}
                selected
                onClick={() => {
                  navigator.clipboard.writeText(flclashRules);
                  onToast("已复制 FlClash 直连规则");
                }}
              />
            </div>
            <div className="jf-body">粘贴到 FlClash rules 顶部，避免 TUN 接管公司内网流量。</div>
            <pre className="jf-code-box">{flclashRules}</pre>
          </div>
        </JewelPlate>
      )}
    </div>
  );
}
