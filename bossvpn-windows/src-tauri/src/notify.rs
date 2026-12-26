use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use bossvpn_core::{DaemonStatus, RuntimeSnapshot};
use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;

static USER_DISCONNECTING: AtomicBool = AtomicBool::new(false);

pub struct UserDisconnectGuard;

impl UserDisconnectGuard {
    pub fn new() -> Self {
        USER_DISCONNECTING.store(true, Ordering::Relaxed);
        Self
    }
}

impl Drop for UserDisconnectGuard {
    fn drop(&mut self) {
        USER_DISCONNECTING.store(false, Ordering::Relaxed);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Down,
    Connecting,
    Connected,
    Reconnecting,
    Disconnecting,
}

impl Phase {
    fn from_snapshot(snapshot: &RuntimeSnapshot) -> Self {
        match snapshot.status {
            DaemonStatus::VpnReady => Phase::Connected,
            DaemonStatus::Connecting => Phase::Connecting,
            DaemonStatus::Reconnecting => Phase::Reconnecting,
            DaemonStatus::Disconnecting => Phase::Disconnecting,
            DaemonStatus::LocalReady | DaemonStatus::Degraded => Phase::Down,
        }
    }

    fn is_active(self) -> bool {
        matches!(
            self,
            Phase::Connecting | Phase::Connected | Phase::Reconnecting
        )
    }
}

#[derive(Default)]
pub struct Notifier {
    last_phase: Option<Phase>,
    online: Option<bool>,
    offline_since: Option<Instant>,
    offline_notified: bool,
    reconnected_after_notice: bool,
}

impl Notifier {
    pub fn on_online(&mut self, online: bool) {
        let was_online = self.online;
        self.online = Some(online);
        if online {
            self.offline_since = None;
            if was_online == Some(false) && self.offline_notified {
                self.reconnected_after_notice = true;
                self.offline_notified = false;
            }
        } else if was_online != Some(false) {
            self.offline_since = Some(Instant::now());
        }
    }

    pub fn check_offline(&mut self, app: &AppHandle) {
        if self.online != Some(false) || self.offline_notified {
            return;
        }
        let Some(since) = self.offline_since else {
            return;
        };
        if since.elapsed() < Duration::from_secs(5) {
            return;
        }
        if self.last_phase.map(Phase::is_active).unwrap_or(false) {
            self.offline_notified = true;
            send(app, "BossVPN 连接已断开", "守护进程已离线，VPN 隧道已断开。");
        }
    }

    pub fn on_state(&mut self, app: &AppHandle, snapshot: &RuntimeSnapshot) {
        let phase = Phase::from_snapshot(snapshot);
        let previous = self.last_phase;
        self.last_phase = Some(phase);

        if self.online == Some(false) {
            return;
        }

        if self.reconnected_after_notice {
            self.reconnected_after_notice = false;
            if phase == Phase::Connected {
                send(app, "BossVPN 已恢复连接", "VPN 隧道已恢复。");
                return;
            }
        }

        let Some(previous) = previous else {
            return;
        };
        if previous == phase {
            return;
        }
        if phase == Phase::Down && USER_DISCONNECTING.load(Ordering::Relaxed) {
            return;
        }

        match (previous, phase) {
            (Phase::Connected, Phase::Reconnecting) => {
                send(app, "BossVPN 连接中断", "网络可能已断开，正在自动重连…");
            }
            (Phase::Connecting, Phase::Connected) => {
                send(app, "BossVPN 已连接", "VPN 隧道已建立。");
            }
            (Phase::Reconnecting, Phase::Connected) => {
                send(app, "BossVPN 已重新连接", "VPN 隧道已恢复。");
            }
            (Phase::Connecting, Phase::Down) => {
                let body = snapshot
                    .last_error
                    .clone()
                    .unwrap_or_else(|| "未能建立 VPN 隧道，已切回本地线路。".to_string());
                send(app, "BossVPN 连接失败", &body);
            }
            (Phase::Connected, Phase::Down) | (Phase::Reconnecting, Phase::Down) => {
                let body = snapshot
                    .last_error
                    .clone()
                    .unwrap_or_else(|| "VPN 隧道已断开，已切回本地线路。".to_string());
                send(app, "BossVPN 连接已断开", &body);
            }
            _ => {}
        }
    }
}

fn send(app: &AppHandle, title: &str, body: &str) {
    let _ = app
        .notification()
        .builder()
        .title(title)
        .body(body)
        .show();
}
