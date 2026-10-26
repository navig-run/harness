//! Persistent domain model. Everything in `state.json` that is not a secret lives here:
//! connections, the restore list of native windows, and settings.
//!
//! Secrets are deliberately absent from this module: DSH browser-session tokens are held in
//! memory only and the resulting cookie stays inside each connection's WebView2 data directory.

use serde::{Deserialize, Serialize};

/// Bumped whenever the on-disk shape changes in a way that needs a migration.
pub const SCHEMA_VERSION: u32 = 1;

/// Prefix every profile this app creates uses, so discovery can tell generated profiles from
/// the user's own without guessing.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConnectionKind {
    /// We start the DSH profile ourselves and own the process.
    LocalManaged,
    /// A DSH instance somebody else started locally; we only attach.
    LocalExisting,
    /// An explicitly configured HTTP(S) endpoint.
    RemoteDirect,
    /// An endpoint reached through the operator's own tunnel/VPN/proxy.
    RemoteTunnel,
}

impl ConnectionKind {
    /// Only `LocalManaged` may ever stop a process.
    pub fn owns_process(self) -> bool {
        matches!(self, Self::LocalManaged)
    }

    pub fn is_local(self) -> bool {
        matches!(self, Self::LocalManaged | Self::LocalExisting)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::LocalManaged => "localManaged",
            Self::LocalExisting => "localExisting",
            Self::RemoteDirect => "remoteDirect",
            Self::RemoteTunnel => "remoteTunnel",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CloseBehavior {
    /// Leave the DSH process running when its windows close (default: the process is cheap and
    /// the session survives).
    KeepRunning,
    /// Stop the process we started once its last window closes.
    StopProcess,
}

impl Default for CloseBehavior {
    fn default() -> Self {
        Self::KeepRunning
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WindowBehavior {
    /// Focus an existing window for this connection instead of opening another one.
    FocusExisting,
    /// Always open an additional window.
    NewWindow,
}

impl Default for WindowBehavior {
    fn default() -> Self {
        Self::FocusExisting
    }
}

/// What a probe actually proved. `Connected` is only reported when the endpoint answered with a
/// DSH frontend and no authentication was required; `AuthRequired` means a DSH web server
/// answered but the request had no browser session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HealthState {
    Unknown,
    Connected,
    /// A DSH web server answered 401 — compatible, but this client holds no session.
    AuthRequired,
    /// Reachable, answered, but not a recognisable DSH surface.
    Incompatible,
    /// The DSH trust fence refused the request authority.
    Blocked,
    TlsError,
    Offline,
    Timeout,
    /// Local managed connection whose profile exists but is not started.
    Stopped,
}

impl HealthState {
    /// Stable ASCII key used by the UI and by log lines.
    pub fn as_key(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Connected => "connected",
            Self::AuthRequired => "authRequired",
            Self::Incompatible => "incompatible",
            Self::Blocked => "blocked",
            Self::TlsError => "tlsError",
            Self::Offline => "offline",
            Self::Timeout => "timeout",
            Self::Stopped => "stopped",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthStatus {
    pub state: HealthState,
    /// Epoch milliseconds; `None` until the first probe.
    pub checked_at: Option<i64>,
    pub detail: Option<String>,
}

impl HealthStatus {
    /// A fresh status stamped with the current time.
    pub fn new(state: HealthState, detail: impl Into<String>) -> Self {
        Self {
            state,
            checked_at: Some(crate::now_ms()),
            detail: Some(detail.into()),
        }
    }
}

impl Default for HealthState {
    fn default() -> Self {
        Self::Unknown
    }
}


#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Connection {
    pub id: String,
    pub name: String,
    pub kind: ConnectionKind,
    /// Present for every kind except `LocalManaged`, where the endpoint comes from the launch.
    #[serde(default)]
    pub endpoint: Option<String>,
    /// `LocalManaged` only: the DSH profile to boot.
    #[serde(default)]
    pub profile: Option<String>,
    /// `LocalManaged` only: a preferred loopback port, so the browser cookie (which is bound to
    /// `host:port`) survives app restarts.
    #[serde(default)]
    pub preferred_port: Option<u16>,
    #[serde(default)]
    pub window_behavior: WindowBehavior,
    #[serde(default)]
    pub close_behavior: CloseBehavior,
    #[serde(default)]
    pub auto_connect: bool,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub health: HealthStatus,
    /// Epoch milliseconds of the last successful open.
    #[serde(default)]
    pub last_connected_at: Option<i64>,
    /// Last loopback port a managed launch actually used (never a secret).
    #[serde(default)]
    pub last_port: Option<u16>,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Connection {
    pub fn new(kind: ConnectionKind, name: impl Into<String>) -> Self {
        let now = crate::now_ms();
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            name: name.into(),
            kind,
            endpoint: None,
            profile: None,
            preferred_port: None,
            window_behavior: WindowBehavior::default(),
            close_behavior: CloseBehavior::default(),
            auto_connect: false,
            favorite: false,
            tags: Vec::new(),
            health: HealthStatus::default(),
            last_connected_at: None,
            last_port: None,
            created_at: now,
            updated_at: now,
        }
    }

    /// True when this connection is allowed to stop a process.
    pub fn may_stop_process(&self) -> bool {
        self.kind.owns_process()
    }
}

/// One native window. Window identity is its own thing: a connection can own several windows.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowRecord {
    pub id: String,
    /// Tauri window label, `dsh-<id>`.
    pub label: String,
    pub connection_id: String,
    pub title: String,
    #[serde(default)]
    pub x: Option<i32>,
    #[serde(default)]
    pub y: Option<i32>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    pub opened_at: i64,
}

impl WindowRecord {
    /// A fresh window identity. Deliberately independent of the connection id: one connection may
    /// own several windows at the same time.
    pub fn new(connection_id: &str, connection_name: &str) -> Self {
        let id = uuid::Uuid::new_v4().to_string();
        Self {
            label: format!("dsh-{id}"),
            title: connection_name.to_string(),
            connection_id: connection_id.to_string(),
            id,
            x: None,
            y: None,
            width: Some(1180),
            height: Some(820),
            opened_at: crate::now_ms(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// Reopen the windows that were open when the app last quit.
    #[serde(default = "yes")]
    pub restore_windows: bool,
    /// Ask the OS for the connection's preferred port instead of a random one.
    #[serde(default = "yes")]
    pub stable_ports: bool,
    /// Keep the manager in the tray when its window is closed.
    #[serde(default = "yes")]
    pub run_in_tray: bool,
    /// Stop processes this app started when the app exits.
    #[serde(default)]
    pub stop_owned_on_exit: bool,
    #[serde(default = "default_launch_timeout")]
    pub launch_timeout_ms: u64,
    #[serde(default = "default_probe_timeout")]
    pub probe_timeout_ms: u64,
    #[serde(default)]
    pub default_connection_id: Option<String>,
    /// Global hotkey that reveals the manager; `null` disables registration.
    #[serde(default = "default_hotkey")]
    pub global_hotkey: Option<String>,
}

fn yes() -> bool {
    true
}

fn default_launch_timeout() -> u64 {
    60_000
}

fn default_probe_timeout() -> u64 {
    4_000
}

fn default_hotkey() -> Option<String> {
    Some("Control+Alt+Space".to_string())
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            restore_windows: true,
            stable_ports: true,
            run_in_tray: true,
            stop_owned_on_exit: false,
            launch_timeout_ms: default_launch_timeout(),
            probe_timeout_ms: default_probe_timeout(),
            default_connection_id: None,
            global_hotkey: default_hotkey(),
        }
    }
}

/// Bookkeeping for the legacy DSH Switch settings file, so the import happens exactly once.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LegacyImport {
    pub source: String,
    pub imported_at: i64,
    pub connection_id: String,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppState {
    pub schema_version: u32,
    #[serde(default)]
    pub connections: Vec<Connection>,
    #[serde(default)]
    pub windows: Vec<WindowRecord>,
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub legacy: Option<LegacyImport>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            connections: Vec::new(),
            windows: Vec::new(),
            settings: Settings::default(),
            legacy: None,
        }
    }
}

impl AppState {
    pub fn find(&self, id: &str) -> Option<&Connection> {
        self.connections.iter().find(|c| c.id == id)
    }

    pub fn find_mut(&mut self, id: &str) -> Option<&mut Connection> {
        self.connections.iter_mut().find(|c| c.id == id)
    }

    pub fn windows_of(&self, connection_id: &str) -> Vec<&WindowRecord> {
        self.windows
            .iter()
            .filter(|w| w.connection_id == connection_id)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connection_ids_are_unique_and_stable_in_shape() {
        let a = Connection::new(ConnectionKind::LocalManaged, "a");
        let b = Connection::new(ConnectionKind::LocalManaged, "a");
        assert_ne!(a.id, b.id);
        assert_eq!(a.id.len(), 36);
    }

    #[test]
    fn only_local_managed_connections_may_stop_processes() {
        for kind in [
            ConnectionKind::LocalManaged,
            ConnectionKind::LocalExisting,
            ConnectionKind::RemoteDirect,
            ConnectionKind::RemoteTunnel,
        ] {
            let c = Connection::new(kind, "x");
            assert_eq!(c.may_stop_process(), kind == ConnectionKind::LocalManaged);
        }
    }

    #[test]
    fn defaults_are_safe() {
        let s = Settings::default();
        assert!(s.restore_windows);
        assert!(s.stable_ports);
        assert!(!s.stop_owned_on_exit);
        assert_eq!(Settings::default().default_connection_id, None);
    }

    #[test]
    fn state_round_trips_with_unknown_fields_tolerated() {
        let state = AppState::default();
        let json = serde_json::to_string(&state).unwrap();
        let back: AppState = serde_json::from_str(&json).unwrap();
        assert_eq!(back.schema_version, SCHEMA_VERSION);
        // An older file without `settings` still loads with defaults.
        let sparse: AppState = serde_json::from_str("{\"schemaVersion\":1}").unwrap();
        assert!(sparse.settings.restore_windows);
        assert!(sparse.connections.is_empty());
    }

    #[test]
    fn health_default_is_unknown() {
        assert_eq!(HealthStatus::default().state, HealthState::Unknown);
        assert!(HealthStatus::default().checked_at.is_none());
    }
}
