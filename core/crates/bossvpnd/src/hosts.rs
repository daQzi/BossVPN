use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};
use bossvpn_core::{
    AppConfig, HostAliasMode, RouteMode, DEFAULT_BACKUP_ROOT, DEFAULT_HOSTS_FILE,
    HOSTS_BEGIN_MARKER, HOSTS_END_MARKER, HOSTS_ORIGINAL_PATH, HOSTS_STATE_PATH,
    LEGACY_HOSTS_BEGIN_MARKER, LEGACY_HOSTS_END_MARKER, LEGACY_HOSTS_ORIGINAL_PATH,
};
use chrono::Local;

#[derive(Debug, Clone)]
pub struct HostsManager {
    pub hosts_file: PathBuf,
    pub state_file: PathBuf,
    pub original_file: PathBuf,
    pub backup_root: PathBuf,
    pub flush_dns: bool,
    pub enabled: bool,
}

impl HostsManager {
    pub fn system_default() -> Self {
        Self {
            hosts_file: PathBuf::from(DEFAULT_HOSTS_FILE),
            state_file: PathBuf::from(HOSTS_STATE_PATH),
            original_file: PathBuf::from(HOSTS_ORIGINAL_PATH),
            backup_root: PathBuf::from(DEFAULT_BACKUP_ROOT),
            flush_dns: true,
            enabled: true,
        }
    }

    pub fn build_entries(config: &AppConfig, mode: RouteMode) -> Vec<(String, String)> {
        let mut entries = Vec::new();
        for svc in &config.services {
            if !svc.enabled {
                continue;
            }
            for domain in &svc.domains {
                entries.push(("127.0.0.1".to_string(), domain.clone()));
            }
        }
        for alias in &config.host_aliases {
            if !alias.enabled {
                continue;
            }
            match alias.mode {
                HostAliasMode::DirectHosts => {
                    let raw = match mode {
                        RouteMode::Local => alias.local_host.as_deref(),
                        RouteMode::Vpn => alias.vpn_host.as_deref().or(alias.local_host.as_deref()),
                    };
                    if let Some(raw_host) = raw {
                        if let Ok(resolved) = config.expand_template(raw_host) {
                            entries.push((resolved, alias.domain.clone()));
                        }
                    }
                }
                HostAliasMode::TcpProxy => {
                    if let Some(ref vip) = alias.vip {
                        entries.push((vip.clone(), alias.domain.clone()));
                    }
                }
            }
        }
        entries
    }

    pub fn sync(&self, config: &AppConfig, mode: RouteMode) -> Result<bool> {
        if !self.enabled {
            return Ok(false);
        }
        let desired = Self::build_entries(config, mode);
        let desired_domains: BTreeSet<String> = desired.iter().map(|(_, d)| d.clone()).collect();

        let existing = fs::read_to_string(&self.hosts_file)
            .with_context(|| format!("read {}", self.hosts_file.display()))?;

        // Backup before modifying
        if let Err(e) = self.backup_hosts(&existing) {
            tracing::warn!("hosts backup failed (continuing cautiously): {e}");
        }

        // Load previously managed domain list
        let old_domains: BTreeSet<String> = fs::read_to_string(&self.state_file)
            .unwrap_or_default()
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect();

        let mut all_managed = old_domains.clone();
        for d in &desired_domains {
            all_managed.insert(d.clone());
        }
        let newly_added: BTreeSet<String> = desired_domains
            .difference(&old_domains)
            .cloned()
            .collect();

        // Strip both BossVPN and legacy Company Network blocks
        let base = strip_marked_block(&existing, HOSTS_BEGIN_MARKER, HOSTS_END_MARKER);
        let base = strip_marked_block(&base, LEGACY_HOSTS_BEGIN_MARKER, LEGACY_HOSTS_END_MARKER);

        // Migrate pre-existing original lines from legacy tool if present
        let mut original_lines: BTreeSet<String> = fs::read_to_string(&self.original_file)
            .unwrap_or_default()
            .lines()
            .map(String::from)
            .filter(|l| !l.trim().is_empty())
            .collect();
        if !self.original_file.exists() && Path::new(LEGACY_HOSTS_ORIGINAL_PATH).exists() {
            if let Ok(legacy_orig) = fs::read_to_string(LEGACY_HOSTS_ORIGINAL_PATH) {
                for l in legacy_orig.lines() {
                    if !l.trim().is_empty() {
                        original_lines.insert(l.to_string());
                    }
                }
            }
        }
        if !newly_added.is_empty() {
            for captured in capture_matching_host_lines(&base, &newly_added) {
                original_lines.insert(captured);
            }
        }

        let cleaned = remove_host_names(&base, &all_managed);
        let mut result = cleaned;
        if !result.is_empty() && !result.ends_with('\n') {
            result.push('\n');
        }
        if !desired.is_empty() {
            result.push_str(HOSTS_BEGIN_MARKER);
            result.push('\n');
            for (ip, domain) in &desired {
                result.push_str(&format!("{ip} {domain}\n"));
            }
            result.push_str(HOSTS_END_MARKER);
            result.push('\n');
        }

        write_atomic(&self.hosts_file, &result)?;

        let state_content = desired_domains
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("\n")
            + if desired_domains.is_empty() { "" } else { "\n" };
        if let Some(parent) = self.state_file.parent() {
            let _ = fs::create_dir_all(parent);
        }
        write_atomic(&self.state_file, &state_content)?;

        if !original_lines.is_empty() {
            let orig_content = original_lines
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join("\n")
                + "\n";
            if let Some(parent) = self.original_file.parent() {
                let _ = fs::create_dir_all(parent);
            }
            write_atomic(&self.original_file, &orig_content)?;
        }

        if self.flush_dns {
            flush_system_dns();
        }
        Ok(true)
    }

    pub fn is_synced(&self, config: &AppConfig, mode: RouteMode) -> bool {
        if !self.enabled {
            return false;
        }
        let Ok(content) = fs::read_to_string(&self.hosts_file) else {
            return false;
        };
        let desired = Self::build_entries(config, mode);
        if desired.is_empty() {
            return true;
        }
        let block = extract_marked_block(&content, HOSTS_BEGIN_MARKER, HOSTS_END_MARKER);
        let Some(block) = block else {
            return false;
        };
        desired
            .iter()
            .all(|(ip, domain)| block.lines().any(|l| l.trim() == format!("{ip} {domain}")))
    }

    pub fn uninstall(&self) -> Result<()> {
        let existing = fs::read_to_string(&self.hosts_file)
            .with_context(|| format!("read {}", self.hosts_file.display()))?;
        let _ = self.backup_hosts(&existing);

        let managed: BTreeSet<String> = fs::read_to_string(&self.state_file)
            .unwrap_or_default()
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect();

        let base = strip_marked_block(&existing, HOSTS_BEGIN_MARKER, HOSTS_END_MARKER);
        let mut cleaned = remove_host_names(&base, &managed);

        if let Ok(orig) = fs::read_to_string(&self.original_file) {
            if !orig.trim().is_empty() {
                if !cleaned.is_empty() && !cleaned.ends_with('\n') {
                    cleaned.push('\n');
                }
                cleaned.push_str(&orig);
                if !cleaned.ends_with('\n') {
                    cleaned.push('\n');
                }
            }
        }

        write_atomic(&self.hosts_file, &cleaned)?;
        let _ = fs::remove_file(&self.state_file);
        let _ = fs::remove_file(&self.original_file);
        if self.flush_dns {
            flush_system_dns();
        }
        Ok(())
    }

    fn backup_hosts(&self, content: &str) -> Result<()> {
        let ts = Local::now().format("%Y%m%d-%H%M%S");
        let dir = self.backup_root.join(format!("bossvpn-{ts}"));
        fs::create_dir_all(&dir)?;
        fs::write(dir.join("hosts"), content)?;
        Ok(())
    }
}

pub fn flush_system_dns() {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = Command::new("/usr/bin/dscacheutil")
            .arg("-flushcache")
            .status();
        let _ = Command::new("/usr/bin/killall")
            .args(["-HUP", "mDNSResponder"])
            .status();
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("ipconfig")
            .arg("/flushdns")
            .creation_flags(0x0800_0000)
            .status();
    }
}

fn strip_marked_block(input: &str, begin: &str, end: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut skip = false;
    for line in input.lines() {
        let trimmed = line.trim();
        if trimmed == begin {
            skip = true;
            continue;
        }
        if trimmed == end {
            skip = false;
            continue;
        }
        if !skip {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

fn extract_marked_block<'a>(input: &'a str, begin: &str, end: &str) -> Option<String> {
    let mut out = String::new();
    let mut inside = false;
    let mut found = false;
    for line in input.lines() {
        let trimmed = line.trim();
        if trimmed == begin {
            inside = true;
            found = true;
            continue;
        }
        if trimmed == end {
            inside = false;
            continue;
        }
        if inside {
            out.push_str(line);
            out.push('\n');
        }
    }
    if found {
        Some(out)
    } else {
        None
    }
}

fn capture_matching_host_lines(input: &str, wanted: &BTreeSet<String>) -> Vec<String> {
    let mut captured = Vec::new();
    for line in input.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let data = trimmed.split('#').next().unwrap_or("");
        let fields: Vec<&str> = data.split_whitespace().collect();
        if fields.len() >= 2 && fields[1..].iter().any(|h| wanted.contains(*h)) {
            captured.push(line.to_string());
        }
    }
    captured
}

fn remove_host_names(input: &str, wanted: &BTreeSet<String>) -> String {
    if wanted.is_empty() {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    for line in input.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            out.push_str(line);
            out.push('\n');
            continue;
        }
        let (data, comment) = match line.find('#') {
            Some(idx) => (&line[..idx], Some(&line[idx..])),
            None => (line, None),
        };
        let fields: Vec<&str> = data.split_whitespace().collect();
        if fields.len() < 2 {
            out.push_str(line);
            out.push('\n');
            continue;
        }
        let mut changed = false;
        let mut kept = Vec::new();
        for host in &fields[1..] {
            if wanted.contains(*host) {
                changed = true;
            } else {
                kept.push(*host);
            }
        }
        if !changed {
            out.push_str(line);
            out.push('\n');
        } else if !kept.is_empty() {
            out.push_str(fields[0]);
            for k in kept {
                out.push(' ');
                out.push_str(k);
            }
            if let Some(c) = comment {
                out.push(' ');
                out.push_str(c);
            }
            out.push('\n');
        } else if let Some(c) = comment {
            out.push_str(c);
            out.push('\n');
        }
    }
    out
}

fn write_atomic(path: &Path, content: &str) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("path has no parent: {}", path.display()))?;
    let tmp = parent.join(format!(
        ".{}.bossvpn.tmp.{}",
        path.file_name().unwrap_or_default().to_string_lossy(),
        std::process::id()
    ));
    fs::write(&tmp, content).with_context(|| format!("write temp {}", tmp.display()))?;
    if fs::rename(&tmp, path).is_err() {
        // Fallback on Windows when Defender or another handle briefly prevents atomic rename
        let _ = fs::remove_file(&tmp);
        fs::write(path, content).with_context(|| format!("write {}", path.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use bossvpn_core::{
        EndpointVar, HostAlias, HttpRouteTarget, ProxyConfig, ServiceRule, VpnConfig,
    };

    fn test_config() -> AppConfig {
        AppConfig {
            schema_version: 2,
            proxy: ProxyConfig::default(),
            endpoints: vec![EndpointVar {
                id: "office-db".into(),
                name: "DB".into(),
                host: "10.10.2.30".into(),
                note: String::new(),
            }],
            vpn: VpnConfig {
                active_profile_id: "p1".into(),
                connect_timeout_seconds: 30,
                disconnect_timeout_seconds: 15,
                profiles: vec![],
            },
            services: vec![ServiceRule {
                id: "gitlab".into(),
                name: "GitLab".into(),
                enabled: true,
                domains: vec!["gitlab.example.internal".into(), "git.example.internal".into()],
                tls_domains: vec!["git.example.internal".into()],
                open_url: None,
                local: HttpRouteTarget {
                    upstream: "http://10.10.2.10:80".into(),
                    path_prefix: String::new(),
                    override_host: None,
                    strip_response_headers: vec![],
                },
                vpn: HttpRouteTarget {
                    upstream: "http://10.10.1.10:8900".into(),
                    path_prefix: "/gitlab".into(),
                    override_host: None,
                    strip_response_headers: vec![],
                },
            }],
            host_aliases: vec![
                HostAlias {
                    id: "mysql".into(),
                    name: "MySQL".into(),
                    domain: "mysql.company.local".into(),
                    enabled: true,
                    mode: HostAliasMode::DirectHosts,
                    local_host: Some("${office-db}".into()),
                    vpn_host: Some("10.10.1.30".into()),
                    vip: None,
                    listen_port: None,
                    local_target: None,
                    vpn_target: None,
                    note: String::new(),
                },
                HostAlias {
                    id: "redis".into(),
                    name: "Redis".into(),
                    domain: "redis.company.local".into(),
                    enabled: true,
                    mode: HostAliasMode::TcpProxy,
                    local_host: None,
                    vpn_host: None,
                    vip: Some("127.0.10.1".into()),
                    listen_port: Some(6379),
                    local_target: Some("10.10.2.31:6379".into()),
                    vpn_target: Some("10.10.1.10:16379".into()),
                    note: String::new(),
                },
            ],
            quick_links: vec![],
        }
    }

    #[test]
    fn syncs_preserves_third_party_switches_dual_ip_and_uninstalls() {
        let dir = tempfile::tempdir().unwrap();
        let hosts_file = dir.path().join("hosts");
        fs::write(
            &hosts_file,
            "127.0.0.1 localhost\n\
             # BEGIN COMPANY NETWORK HOSTS\n\
             127.0.0.1 gitlab.example.internal\n\
             # END COMPANY NETWORK HOSTS\n\
             10.10.2.99 mysql.company.local\n\
             127.0.0.1\tlocalhost.sangfor.com.cn\n",
        )
        .unwrap();

        let mgr = HostsManager {
            hosts_file: hosts_file.clone(),
            state_file: dir.path().join("bossvpn.hosts"),
            original_file: dir.path().join("bossvpn.hosts.original"),
            backup_root: dir.path().join("backups"),
            flush_dns: false,
            enabled: true,
        };
        let cfg = test_config();

        mgr.sync(&cfg, RouteMode::Local).unwrap();
        let content = fs::read_to_string(&hosts_file).unwrap();
        assert!(content.contains("127.0.0.1\tlocalhost.sangfor.com.cn"));
        assert!(!content.contains("BEGIN COMPANY NETWORK HOSTS"));
        assert!(content.contains("127.0.0.1 gitlab.example.internal"));
        assert!(content.contains("10.10.2.30 mysql.company.local"));
        assert!(content.contains("127.0.10.1 redis.company.local"));
        assert!(mgr.is_synced(&cfg, RouteMode::Local));

        // Switch to VPN mode: DirectHosts updates to vpn_host
        mgr.sync(&cfg, RouteMode::Vpn).unwrap();
        let content_vpn = fs::read_to_string(&hosts_file).unwrap();
        assert!(content_vpn.contains("10.10.1.30 mysql.company.local"));
        assert!(!content_vpn.contains("10.10.2.30 mysql.company.local"));
        assert!(mgr.is_synced(&cfg, RouteMode::Vpn));

        // Uninstall restores original mysql line and preserves sangfor
        mgr.uninstall().unwrap();
        let restored = fs::read_to_string(&hosts_file).unwrap();
        assert!(!restored.contains("BEGIN BOSSVPN HOSTS"));
        assert!(restored.contains("10.10.2.99 mysql.company.local"));
        assert!(restored.contains("127.0.0.1\tlocalhost.sangfor.com.cn"));
    }
}
