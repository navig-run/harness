//! The IPC surface.
//!
//! Every command here is reachable only from the manager window (see `capabilities/default.json`:
//! only the `main` window has a capability). A DSH webview therefore cannot invoke any of this, and
//! no argument can name an arbitrary process or a shell command line.

use crate::endpoint::{self, EndpointError};
use crate::model::{
    AppState, Connection, ConnectionKind, HealthState, HealthStatus, Settings, WindowRecord,
};
use crate::packs;
use crate::probe;
use crate::profiles::{self, DshInstall, ProfileSummary};
use crate::store::Store;
use crate::supervisor::Supervisor;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use url::Url;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiError {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub details: Vec<String>,
}

impl ApiError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
            details: Vec::new(),
        }
    }

    fn with_details(code: &str, message: impl Into<String>, details: Vec<String>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
            details,
        }
    }
}

impl From<String> for ApiError {
    fn from(value: String) -> Self {
        ApiError::new("internal", value)
    }
}

impl From<EndpointError> for ApiError {
    fn from(value: EndpointError) -> Self {
        ApiError::new(&value.code, value.message)
    }
}

pub struct AppRuntime {
    pub store: Store,
    pub data_dir: PathBuf,
    pub supervisor: Supervisor,
    pub state: Mutex<AppState>,
    /// Recovery notices from the last load, surfaced once in the UI.
    pub warnings: Vec<String>,
    /// One-time launch tokens supplied by the operator for an instance this app did not start.
    /// They live in memory only, are used for the next navigation, and are never persisted.
    pending_tokens: Mutex<std::collections::HashMap<String, String>>,
}

impl AppRuntime {
    pub fn new(data_dir: PathBuf) -> Self {
        let store = Store::new(data_dir.clone());
        let report = store.load();
        let mut state = report.state.clone();
        let mut warnings = report.warnings.clone();
        if let Some(recovery) = report.recovery.clone() {
            warnings.push(recovery);
        }
        if let Some(local_appdata) = std::env::var_os("LOCALAPPDATA") {
            if store
                .import_legacy(&mut state, std::path::Path::new(&local_appdata))
                .is_some()
            {
                warnings
                    .push("Imported the last target of the retired DSH Switch app.".to_string());
                let _ = store.save(&state);
            }
        }
        for warning in &warnings {
            eprintln!("navig-harness: {warning}");
        }
        Self {
            store,
            data_dir,
            supervisor: Supervisor::new(),
            state: Mutex::new(state),
            warnings,
            pending_tokens: Mutex::new(std::collections::HashMap::new()),
        }
    }

    fn read(&self) -> Result<std::sync::MutexGuard<'_, AppState>, ApiError> {
        self.state
            .lock()
            .map_err(|_| ApiError::new("internal", "The state lock is poisoned; restart the app."))
    }

    fn save(&self, state: &AppState) -> Result<(), ApiError> {
        self.store
            .save(state)
            .map_err(|e| ApiError::new("persistFailed", e))
    }

    pub fn sessions_dir(&self) -> PathBuf {
        self.data_dir.join("sessions")
    }

    /// Remember a launch token for the next navigation of this connection. Memory only, one use.
    fn remember_token(&self, connection_id: &str, token: &str) {
        if let Ok(mut tokens) = self.pending_tokens.lock() {
            tokens.insert(connection_id.to_string(), token.to_string());
        }
    }

    fn pending_token(&self, connection_id: &str) -> Option<String> {
        self.pending_tokens
            .lock()
            .ok()
            .and_then(|tokens| tokens.get(connection_id).cloned())
    }

    fn forget_token(&self, connection_id: &str) {
        if let Ok(mut tokens) = self.pending_tokens.lock() {
            tokens.remove(connection_id);
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapReport {
    pub state: AppState,
    pub warnings: Vec<String>,
    pub dsh: Option<DshInstall>,
    pub dsh_error: Option<String>,
    pub profiles: Vec<ProfileSummary>,
    pub running: Vec<RunningInfo>,
    pub data_dir: String,
    pub version: String,
    pub dsh_home: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunningInfo {
    pub connection_id: String,
    pub pid: u32,
    pub port: u16,
    pub url: String,
    pub started_at: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionInput {
    pub id: Option<String>,
    pub name: String,
    pub kind: ConnectionKind,
    pub endpoint: String,
    pub profile: Option<String>,
    pub preferred_port: Option<u16>,
    #[serde(default)]
    pub window_behavior: Option<crate::model::WindowBehavior>,
    #[serde(default)]
    pub close_behavior: Option<crate::model::CloseBehavior>,
    #[serde(default)]
    pub auto_connect: bool,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub tags: Vec<String>,
}

fn running_infos(rt: &AppRuntime) -> Vec<RunningInfo> {
    let mut out = Vec::new();
    for id in rt.supervisor.running_ids() {
        if let (Some(port), Some(url)) = (rt.supervisor.port(&id), rt.supervisor.url(&id)) {
            out.push(RunningInfo {
                pid: rt.supervisor.pid(&id).unwrap_or(0),
                started_at: rt.supervisor.started_at(&id).unwrap_or(0),
                connection_id: id,
                port,
                url,
            });
        }
    }
    out
}

/// Bring the persisted state back in line with reality after a restart.
///
/// A `connected` health badge ages badly across a restart: a managed instance this app stopped
/// supervising, or a remote this run has not verified, must not be presented as fact. Window
/// records are deliberately *not* pruned here — restore runs on its own thread a moment later and
/// would be racing this function; `prune_windows` runs once restore has finished.
pub fn reconcile(rt: &AppRuntime) -> Result<(), ApiError> {
    let running: Vec<String> = rt.supervisor.running_ids();
    let mut state = rt.read()?;
    let mut changed = false;

    for connection in state.connections.iter_mut() {
        if connection.kind.owns_process() {
            if !running.iter().any(|id| id == &connection.id)
                && connection.health.state != HealthState::Stopped
            {
                connection.health = HealthStatus::new(
                    HealthState::Stopped,
                    "Not running. Nothing started by this app is serving this connection; press Connect to start it.",
                );
                changed = true;
            }
        } else if connection.health.state == HealthState::Connected {
            connection.health = HealthStatus::new(
                HealthState::Unknown,
                "Not verified since NAVIG Harness started. Press Test to check it.",
            );
            changed = true;
        }
    }

    if changed {
        let snapshot = state.clone();
        rt.save(&snapshot)?;
    }
    Ok(())
}

/// Record that a connection is live, with the port the supervisor actually bound.
///
/// Restore launches a managed instance itself instead of going through `start_connection`, so it
/// calls this to keep the persisted health true without the user pressing anything.
pub fn mark_live(rt: &AppRuntime, connection_id: &str) -> Result<(), ApiError> {
    let port = rt.supervisor.port(connection_id);
    let mut state = rt.read()?.clone();
    let Some(target) = state
        .connections
        .iter_mut()
        .find(|connection| connection.id == connection_id)
    else {
        return Ok(());
    };
    target.last_port = port;
    target.last_connected_at = Some(crate::now_ms());
    target.health = HealthStatus::new(
        HealthState::Connected,
        if target.kind.owns_process() {
            "Started and owned by NAVIG Harness.".to_string()
        } else {
            format!("Attached as a {} connection.", target.kind.as_str())
        },
    );
    rt.save(&state)?;
    *rt.read()? = state;
    Ok(())
}

/// Drop window records whose window no longer exists. Called after restore has finished, so a
/// record is only removed when restore genuinely could not reopen it.
pub fn prune_windows(app: &tauri::AppHandle, rt: &AppRuntime) -> Result<usize, ApiError> {
    let live: Vec<String> = app.webview_windows().keys().cloned().collect();
    let mut state = rt.read()?;
    let before = state.windows.len();
    state
        .windows
        .retain(|window| live.iter().any(|label| label == &window.label));
    let removed = before - state.windows.len();
    if removed > 0 {
        let snapshot = state.clone();
        rt.save(&snapshot)?;
    }
    Ok(removed)
}

#[tauri::command]
pub async fn bootstrap(rt: tauri::State<'_, AppRuntime>) -> Result<BootstrapReport, ApiError> {
    rt.supervisor.reap();
    reconcile(&rt)?;
    let (state, dsh_home) = {
        let state = rt.read()?.clone();
        (state, profiles::dsh_home().display().to_string())
    };
    let (dsh, dsh_error) = match profiles::locate() {
        Ok(install) => (Some(install), None),
        Err(error) => (None, Some(error)),
    };
    let home = PathBuf::from(&dsh_home);
    let profile_list = profiles::discover(&home);
    Ok(BootstrapReport {
        state,
        warnings: rt.warnings.clone(),
        dsh,
        dsh_error,
        profiles: profile_list,
        running: running_infos(&rt),
        data_dir: rt.data_dir.display().to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        dsh_home,
    })
}

#[tauri::command]
pub async fn get_state(rt: tauri::State<'_, AppRuntime>) -> Result<AppState, ApiError> {
    Ok(rt.read()?.clone())
}

#[tauri::command]
pub async fn list_profiles(
    _rt: tauri::State<'_, AppRuntime>,
) -> Result<Vec<ProfileSummary>, ApiError> {
    Ok(profiles::discover(&profiles::dsh_home()))
}

#[tauri::command]
pub async fn create_profile(
    rt: tauri::State<'_, AppRuntime>,
    name: String,
) -> Result<ProfileSummary, ApiError> {
    let home = profiles::dsh_home();
    let created = profiles::create(&home, &name)?;
    // Honest verification: DSH must render a configuration that includes the web app.
    match profiles::locate() {
        Ok(install) => match profiles::verify(&install, &created.name) {
            Ok(lines) => {
                let mut summary = created;
                summary.problem = Some(format!(
                    "Verified: DSH rendered {lines} configuration lines."
                ));
                Ok(summary)
            }
            Err(error) => {
                let _ = &rt;
                Err(ApiError::with_details(
                    "profileUnverified",
                    format!("The profile was created but DSH rejected it: {error}"),
                    vec![format!("Directory: {}", created.path)],
                ))
            }
        },
        Err(error) => Err(ApiError::with_details(
            "dshMissing",
            format!("The profile was created but could not be verified: {error}"),
            vec![format!("Directory: {}", created.path)],
        )),
    }
}

#[tauri::command]
pub async fn save_connection(
    rt: tauri::State<'_, AppRuntime>,
    input: ConnectionInput,
) -> Result<Connection, ApiError> {
    let name = input.name.trim().to_string();
    if name.is_empty() {
        return Err(ApiError::new("nameRequired", "Give the connection a name."));
    }
    if name.len() > 80 {
        return Err(ApiError::new(
            "nameTooLong",
            "Keep the name under 80 characters.",
        ));
    }

    let mut parsed_endpoint: Option<String> = None;
    let mut profile: Option<String> = None;
    // A token pasted with an endpoint is used once, for the next navigation, and never stored.
    let mut supplied_token: Option<String> = None;

    match input.kind {
        ConnectionKind::LocalManaged => {
            let requested = input
                .profile
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .ok_or_else(|| {
                    ApiError::new("profileRequired", "Choose a DSH profile to launch.")
                })?;
            let found = profiles::discover(&profiles::dsh_home())
                .into_iter()
                .find(|candidate| candidate.name == requested)
                .ok_or_else(|| {
                    ApiError::new(
                        "profileMissing",
                        format!("No DSH profile named `{requested}` exists."),
                    )
                })?;
            if found.reserved {
                return Err(ApiError::new(
                    "profileReserved",
                    "The `desktop` profile belongs to the DSH desktop app and cannot be launched here.",
                ));
            }
            if !found.web_capable {
                return Err(ApiError::new(
                    "profileNotWebCapable",
                    format!(
                        "`{}` does not include @deepseek-ai/dsh-web-app, so it has no web UI to open.",
                        found.name
                    ),
                ));
            }
            profile = Some(found.name);
        }
        ConnectionKind::LocalExisting
        | ConnectionKind::RemoteDirect
        | ConnectionKind::RemoteTunnel => {
            let raw = input.endpoint.trim();
            if raw.is_empty() {
                return Err(ApiError::new(
                    "endpointRequired",
                    "Enter the endpoint of the DSH instance.",
                ));
            }
            let parsed = endpoint::parse(raw)?;
            if input.kind == ConnectionKind::RemoteDirect && endpoint::is_loopback(&parsed.url) {
                // Loopback is legitimate for an existing local instance, but the operator asked for
                // a remote direct connection, so say what the parser did instead of guessing.
                return Err(ApiError::new(
                    "loopbackEndpoint",
                    "This is a loopback address; add it as a Local Existing connection instead.",
                ));
            }
            parsed_endpoint = Some(endpoint::display(&parsed.url));
            supplied_token = parsed.access_token.clone();
        }
    }

    let mut state = rt.read()?.clone();
    let existing_index = match &input.id {
        Some(id) => state.connections.iter().position(|c| &c.id == id),
        None => None,
    };
    if let Some(id) = &input.id {
        if existing_index.is_none() {
            return Err(ApiError::new(
                "notFound",
                "That connection no longer exists.",
            ));
        }
        let _ = id;
    }

    let mut connection = match existing_index {
        Some(index) => state.connections[index].clone(),
        None => Connection::new(input.kind, &name),
    };
    if input.id.is_none()
        && state
            .connections
            .iter()
            .any(|other| other.name.eq_ignore_ascii_case(&name))
    {
        return Err(ApiError::new(
            "duplicateName",
            "Another connection already uses that name.",
        ));
    }
    connection.name = name;
    connection.kind = input.kind;
    connection.endpoint = parsed_endpoint;
    connection.profile = profile;
    connection.preferred_port = input.preferred_port.filter(|port| *port != 0);
    if let Some(behavior) = input.window_behavior {
        connection.window_behavior = behavior;
    }
    if let Some(behavior) = input.close_behavior {
        connection.close_behavior = behavior;
    }
    connection.auto_connect = input.auto_connect;
    connection.favorite = input.favorite;
    connection.tags = input
        .tags
        .into_iter()
        .map(|tag| tag.trim().to_string())
        .filter(|tag| !tag.is_empty())
        .take(8)
        .collect();
    connection.updated_at = crate::now_ms();

    match existing_index {
        Some(index) => state.connections[index] = connection.clone(),
        None => {
            if state.settings.default_connection_id.is_none() {
                state.settings.default_connection_id = Some(connection.id.clone());
            }
            state.connections.push(connection.clone());
        }
    }
    rt.save(&state)?;
    *rt.read()? = state;
    if let Some(token) = supplied_token {
        rt.remember_token(&connection.id, &token);
    }
    Ok(connection)
}

#[tauri::command]
pub async fn duplicate_connection(
    rt: tauri::State<'_, AppRuntime>,
    id: String,
) -> Result<Connection, ApiError> {
    let mut state = rt.read()?.clone();
    let source = state
        .connections
        .iter()
        .find(|connection| connection.id == id)
        .cloned()
        .ok_or_else(|| ApiError::new("notFound", "That connection no longer exists."))?;
    let mut copy = Connection::new(source.kind, unique_name(&state, &source.name));
    copy.endpoint = source.endpoint.clone();
    copy.profile = source.profile.clone();
    copy.preferred_port = source.preferred_port;
    copy.window_behavior = source.window_behavior;
    copy.close_behavior = source.close_behavior;
    copy.tags = source.tags.clone();
    state.connections.push(copy.clone());
    rt.save(&state)?;
    *rt.read()? = state;
    Ok(copy)
}

fn unique_name(state: &AppState, base: &str) -> String {
    let mut candidate = format!("{base} copy");
    let mut counter = 2;
    while state
        .connections
        .iter()
        .any(|connection| connection.name.eq_ignore_ascii_case(&candidate))
    {
        candidate = format!("{base} copy {counter}");
        counter += 1;
    }
    candidate
}

#[tauri::command]
pub async fn delete_connection(
    app: AppHandle,
    rt: tauri::State<'_, AppRuntime>,
    id: String,
) -> Result<(), ApiError> {
    // An owned process must not outlive its connection record.
    rt.supervisor.stop(&id);
    close_windows_of(&app, &rt, &id);
    let mut state = rt.read()?.clone();
    state.connections.retain(|connection| connection.id != id);
    state.windows.retain(|window| window.connection_id != id);
    if state.settings.default_connection_id.as_deref() == Some(id.as_str()) {
        state.settings.default_connection_id = state.connections.first().map(|c| c.id.clone());
    }
    rt.save(&state)?;
    *rt.read()? = state;
    Ok(())
}

#[tauri::command]
pub async fn set_default(
    rt: tauri::State<'_, AppRuntime>,
    id: Option<String>,
) -> Result<(), ApiError> {
    let mut state = rt.read()?.clone();
    if let Some(id) = &id {
        if !state
            .connections
            .iter()
            .any(|connection| &connection.id == id)
        {
            return Err(ApiError::new(
                "notFound",
                "That connection no longer exists.",
            ));
        }
    }
    state.settings.default_connection_id = id;
    rt.save(&state)?;
    *rt.read()? = state;
    Ok(())
}

#[tauri::command]
pub async fn toggle_favorite(
    rt: tauri::State<'_, AppRuntime>,
    id: String,
) -> Result<Connection, ApiError> {
    let mut state = rt.read()?.clone();
    let connection = state
        .find_mut(&id)
        .ok_or_else(|| ApiError::new("notFound", "That connection no longer exists."))?;
    connection.favorite = !connection.favorite;
    connection.updated_at = crate::now_ms();
    let updated = connection.clone();
    rt.save(&state)?;
    *rt.read()? = state;
    Ok(updated)
}

#[tauri::command]
pub async fn test_connection(
    rt: tauri::State<'_, AppRuntime>,
    id: String,
) -> Result<HealthStatus, ApiError> {
    let (connection, timeout_ms) = {
        let state = rt.read()?;
        let connection = state
            .connections
            .iter()
            .find(|connection| connection.id == id)
            .cloned()
            .ok_or_else(|| ApiError::new("notFound", "That connection no longer exists."))?;
        (connection, state.settings.probe_timeout_ms)
    };

    let health = if rt.supervisor.is_running(&connection.id) {
        let token = rt.supervisor.token(&connection.id);
        let base = rt
            .supervisor
            .url(&connection.id)
            .and_then(|raw| Url::parse(&raw).ok());
        match base {
            Some(base) => probe::probe(&base, token.as_deref(), timeout_ms),
            None => HealthStatus {
                state: HealthState::Unknown,
                checked_at: None,
                detail: Some("The managed instance is running but its URL is unknown.".to_string()),
            },
        }
    } else if connection.kind == ConnectionKind::LocalManaged {
        HealthStatus {
            state: HealthState::Stopped,
            checked_at: Some(crate::now_ms()),
            detail: Some("Not started. Use Connect to launch the profile.".to_string()),
        }
    } else {
        match connection
            .endpoint
            .as_deref()
            .and_then(|raw| Url::parse(raw).ok())
        {
            Some(base) => {
                let token = rt.pending_token(&connection.id);
                probe::probe(&base, token.as_deref(), timeout_ms)
            }
            None => HealthStatus {
                state: HealthState::Unknown,
                checked_at: None,
                detail: Some("This connection has no endpoint yet.".to_string()),
            },
        }
    };

    let mut state = rt.read()?.clone();
    if let Some(target) = state.connections.iter_mut().find(|c| c.id == id) {
        target.health = health.clone();
        if health.state == HealthState::Connected || health.state == HealthState::AuthRequired {
            target.last_connected_at = Some(crate::now_ms());
        }
    }
    rt.save(&state)?;
    *rt.read()? = state;
    Ok(health)
}

#[tauri::command]
pub async fn discover_instances(
    rt: tauri::State<'_, AppRuntime>,
) -> Result<Vec<probe::DiscoveredInstance>, ApiError> {
    let timeout = rt.read()?.settings.probe_timeout_ms;
    Ok(probe::discover_local_instances(timeout))
}

#[tauri::command]
pub async fn connect(
    app: AppHandle,
    rt: tauri::State<'_, AppRuntime>,
    id: String,
) -> Result<RunningInfo, ApiError> {
    let (connection, settings) = {
        let state = rt.read()?;
        let connection = state
            .connections
            .iter()
            .find(|connection| connection.id == id)
            .cloned()
            .ok_or_else(|| ApiError::new("notFound", "That connection no longer exists."))?;
        (connection, state.settings.clone())
    };

    let info = start_connection(rt.inner(), &connection, &settings)?;
    open_window_for(
        &app,
        rt.inner(),
        &connection,
        None,
        OpenWindowMode::RespectPreference,
    )?;
    Ok(info)
}

/// Start (or attach to) a connection without opening a window.
pub fn start_connection(
    rt: &AppRuntime,
    connection: &Connection,
    settings: &Settings,
) -> Result<RunningInfo, ApiError> {
    let info = if connection.kind.owns_process() {
        if rt.supervisor.is_running(&connection.id) {
            let port = rt.supervisor.port(&connection.id).unwrap_or(0);
            RunningInfo {
                connection_id: connection.id.clone(),
                pid: rt.supervisor.pid(&connection.id).unwrap_or(0),
                port,
                url: rt.supervisor.url(&connection.id).unwrap_or_default(),
                started_at: rt.supervisor.started_at(&connection.id).unwrap_or(0),
            }
        } else {
            let profile = connection.profile.clone().ok_or_else(|| {
                ApiError::new("profileRequired", "This connection has no profile.")
            })?;
            let install = profiles::locate().map_err(|error| ApiError::new("dshMissing", error))?;
            let launch = rt
                .supervisor
                .launch(
                    &connection.id,
                    &profile,
                    &install,
                    connection.preferred_port,
                    settings.launch_timeout_ms,
                )
                .map_err(|error| {
                    ApiError::with_details(&error.code, error.message, error.log_tail)
                })?;
            RunningInfo {
                connection_id: connection.id.clone(),
                pid: launch.pid,
                port: launch.port,
                url: launch.url,
                started_at: crate::now_ms(),
            }
        }
    } else {
        let raw = connection
            .endpoint
            .clone()
            .ok_or_else(|| ApiError::new("endpointRequired", "This connection has no endpoint."))?;
        let parsed = endpoint::parse(&raw)?;
        let health = probe::probe(&parsed.url, None, settings.probe_timeout_ms);
        if health.state == HealthState::Offline || health.state == HealthState::Timeout {
            return Err(ApiError::new(
                "unreachable",
                health
                    .detail
                    .unwrap_or_else(|| "The instance did not answer.".to_string()),
            ));
        }
        RunningInfo {
            connection_id: connection.id.clone(),
            pid: 0,
            port: parsed.url.port_or_known_default().unwrap_or(0),
            url: endpoint::display(&parsed.url),
            started_at: crate::now_ms(),
        }
    };

    // Persist the observed port and success time.
    {
        let mut state = rt.read()?.clone();
        if let Some(target) = state.connections.iter_mut().find(|c| c.id == connection.id) {
            target.last_port = Some(info.port);
            target.last_connected_at = Some(crate::now_ms());
            target.health = HealthStatus::new(
                HealthState::Connected,
                if connection.kind.owns_process() {
                    "Started and owned by NAVIG Harness.".to_string()
                } else {
                    format!("Attached as a {} connection.", connection.kind.as_str())
                },
            );
        }
        rt.save(&state)?;
        *rt.read()? = state;
    }
    Ok(info)
}

#[tauri::command]
pub async fn disconnect(
    app: AppHandle,
    rt: tauri::State<'_, AppRuntime>,
    id: String,
) -> Result<(), ApiError> {
    close_windows_of(&app, &rt, &id);
    let stopped = rt.supervisor.stop(&id);
    let mut state = rt.read()?.clone();
    if let Some(target) = state.connections.iter_mut().find(|c| c.id == id) {
        target.health = HealthStatus {
            state: HealthState::Stopped,
            checked_at: Some(crate::now_ms()),
            detail: Some(if stopped {
                "Disconnected; the process NAVIG Harness started was stopped.".to_string()
            } else {
                "Disconnected. No process owned by NAVIG Harness was running.".to_string()
            }),
        };
    }
    rt.save(&state)?;
    *rt.read()? = state;
    Ok(())
}

#[tauri::command]
pub async fn open_window(
    app: AppHandle,
    rt: tauri::State<'_, AppRuntime>,
    id: String,
) -> Result<WindowRecord, ApiError> {
    let (connection, settings) = {
        let state = rt.read()?;
        let connection = state
            .connections
            .iter()
            .find(|connection| connection.id == id)
            .cloned()
            .ok_or_else(|| ApiError::new("notFound", "That connection no longer exists."))?;
        (connection, state.settings.clone())
    };
    let _ = settings;
    open_window_for(&app, &rt, &connection, None, OpenWindowMode::ForceNew)
}

fn resolve_url(rt: &AppRuntime, connection: &Connection) -> Result<Url, ApiError> {
    if let Some(authed) = rt.supervisor.authed_url(&connection.id) {
        return Ok(authed);
    }
    let raw = connection.endpoint.clone().ok_or_else(|| {
        ApiError::new(
            "noEndpoint",
            if connection.kind.is_local() {
                "This local connection is not running; connect first.".to_string()
            } else {
                "This connection has no endpoint.".to_string()
            },
        )
    })?;
    let base = endpoint::parse(&raw)?.url;
    // An operator-supplied launch token is spent on this navigation: the exchange sets the cookie in
    // this connection's own WebView2 jar, and the token itself is dropped right afterwards.
    match rt.pending_token(&connection.id) {
        Some(token) => Ok(endpoint::with_token(&base, &token)),
        None => Ok(base),
    }
}

/// Whether an open request may reuse an existing window or must create another one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenWindowMode {
    RespectPreference,
    ForceNew,
}

pub fn open_window_for(
    app: &AppHandle,
    rt: &AppRuntime,
    connection: &Connection,
    preset: Option<&WindowRecord>,
    mode: OpenWindowMode,
) -> Result<WindowRecord, ApiError> {
    let url = resolve_url(rt, connection)?;

    if mode == OpenWindowMode::RespectPreference
        && connection.window_behavior == crate::model::WindowBehavior::FocusExisting
    {
        if let Some(existing) = live_window_of(app, rt, &connection.id) {
            if let Some(window) = app.get_webview_window(&existing.label) {
                let _ = window.set_focus();
                let _ = window.unminimize();
            }
            return Ok(existing);
        }
    }

    let mut record = WindowRecord::new(&connection.id, &connection.name);
    if let Some(previous) = preset {
        record.x = previous.x;
        record.y = previous.y;
        record.width = previous.width;
        record.height = previous.height;
    }
    let sessions = rt.sessions_dir().join(&connection.id);
    std::fs::create_dir_all(&sessions).map_err(|e| {
        ApiError::new(
            "sessionDir",
            format!("Could not create the session store: {e}"),
        )
    })?;

    let allowed = url.clone();
    let width = f64::from(record.width.unwrap_or(1180)).clamp(760.0, 8000.0);
    let height = f64::from(record.height.unwrap_or(820)).clamp(520.0, 8000.0);
    let mut builder =
        WebviewWindowBuilder::new(app, &record.label, WebviewUrl::External(url.clone()))
            .title(format!("{} — NAVIG Harness", connection.name))
            .inner_size(width, height)
            .min_inner_size(760.0, 520.0)
            .data_directory(sessions)
            .on_navigation(move |candidate| endpoint::same_origin(candidate, &allowed))
            .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny);
    if let (Some(x), Some(y)) = (record.x, record.y) {
        builder = builder.position(f64::from(x), f64::from(y));
    }
    let window = builder
        .build()
        .map_err(|e| ApiError::new("windowFailed", format!("Could not open the window: {e}")))?;
    let _ = window.set_focus();
    // The token did its job in the navigation; keep nothing behind.
    rt.forget_token(&connection.id);

    {
        let mut state = rt.read()?.clone();
        // Keep every other live window (a connection may own several); drop stale records.
        let live = app.webview_windows();
        state
            .windows
            .retain(|window| window.id == record.id || live.contains_key(&window.label));
        state.windows.push(record.clone());
        rt.save(&state)?;
        *rt.read()? = state;
    }
    Ok(record)
}

fn live_window_of(app: &AppHandle, rt: &AppRuntime, connection_id: &str) -> Option<WindowRecord> {
    let state = rt.read().ok()?;
    let windows = app.webview_windows();
    state
        .windows
        .iter()
        .find(|record| record.connection_id == connection_id && windows.contains_key(&record.label))
        .cloned()
}

#[tauri::command]
pub async fn close_window(
    app: AppHandle,
    rt: tauri::State<'_, AppRuntime>,
    window_id: String,
) -> Result<(), ApiError> {
    let record = {
        let state = rt.read()?;
        state
            .windows
            .iter()
            .find(|window| window.id == window_id)
            .cloned()
            .ok_or_else(|| ApiError::new("notFound", "That window is not open anymore."))?
    };
    if let Some(window) = app.get_webview_window(&record.label) {
        let _ = window.close();
    }
    let mut state = rt.read()?.clone();
    state.windows.retain(|window| window.id != window_id);
    rt.save(&state)?;
    *rt.read()? = state;
    Ok(())
}

fn close_windows_of(app: &AppHandle, rt: &AppRuntime, connection_id: &str) {
    let labels: Vec<String> = rt
        .read()
        .map(|state| {
            state
                .windows_of(connection_id)
                .iter()
                .map(|window| window.label.clone())
                .collect()
        })
        .unwrap_or_default();
    for label in labels {
        if let Some(window) = app.get_webview_window(&label) {
            let _ = window.close();
        }
    }
}

#[tauri::command]
pub async fn focus_window(
    app: AppHandle,
    rt: tauri::State<'_, AppRuntime>,
    window_id: String,
) -> Result<(), ApiError> {
    let record = {
        let state = rt.read()?;
        state
            .windows
            .iter()
            .find(|window| window.id == window_id)
            .cloned()
            .ok_or_else(|| ApiError::new("notFound", "That window is not open anymore."))?
    };
    let window = app
        .get_webview_window(&record.label)
        .ok_or_else(|| ApiError::new("notFound", "That window is not open anymore."))?;
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
    Ok(())
}

/// Reload one embedded DSH webview. Never reloads the manager window.
#[tauri::command]
pub async fn reload_window(
    app: AppHandle,
    rt: tauri::State<'_, AppRuntime>,
    window_id: String,
) -> Result<(), ApiError> {
    let record = {
        let state = rt.read()?;
        state
            .windows
            .iter()
            .find(|window| window.id == window_id)
            .cloned()
            .ok_or_else(|| ApiError::new("notFound", "That window is not open anymore."))?
    };
    let window = app
        .get_webview_window(&record.label)
        .ok_or_else(|| ApiError::new("notFound", "That window is not open anymore."))?;
    window
        .reload()
        .map_err(|e| ApiError::new("reloadFailed", format!("Could not reload: {e}")))
}

#[tauri::command]
pub async fn list_windows(
    app: AppHandle,
    rt: tauri::State<'_, AppRuntime>,
) -> Result<Vec<WindowRecord>, ApiError> {
    let live = app.webview_windows();
    Ok(rt
        .read()?
        .windows
        .iter()
        .filter(|record| live.contains_key(&record.label))
        .cloned()
        .collect())
}

#[tauri::command]
pub async fn connection_logs(
    rt: tauri::State<'_, AppRuntime>,
    id: String,
) -> Result<Vec<String>, ApiError> {
    Ok(rt.supervisor.logs(&id))
}

#[tauri::command]
pub async fn update_settings(
    rt: tauri::State<'_, AppRuntime>,
    settings: Settings,
) -> Result<Settings, ApiError> {
    let mut state = rt.read()?.clone();
    state.settings = settings;
    state.settings.launch_timeout_ms = state.settings.launch_timeout_ms.clamp(5_000, 180_000);
    state.settings.probe_timeout_ms = state.settings.probe_timeout_ms.clamp(500, 15_000);
    let saved = state.settings.clone();
    rt.save(&state)?;
    *rt.read()? = state;
    Ok(saved)
}

#[tauri::command]
pub async fn reveal_profile(
    _rt: tauri::State<'_, AppRuntime>,
    name: String,
) -> Result<String, ApiError> {
    let path = profiles::dsh_home().join("profiles").join(&name);
    if !path.is_dir() {
        return Err(ApiError::new(
            "notFound",
            "That profile directory does not exist.",
        ));
    }
    let opened = std::process::Command::new("explorer")
        .arg(&path)
        .spawn()
        .is_ok();
    if !opened {
        return Err(ApiError::new(
            "revealFailed",
            format!("Could not open {}.", path.display()),
        ));
    }
    Ok(path.display().to_string())
}

#[tauri::command]
pub async fn open_data_dir(rt: tauri::State<'_, AppRuntime>) -> Result<String, ApiError> {
    let path = rt.store.dir().to_path_buf();
    let _ = std::fs::create_dir_all(&path);
    std::process::Command::new("explorer")
        .arg(&path)
        .spawn()
        .map_err(|e| {
            ApiError::new(
                "revealFailed",
                format!("Could not open the data folder: {e}"),
            )
        })?;
    Ok(path.display().to_string())
}

#[tauri::command]
pub async fn stop_managed(rt: tauri::State<'_, AppRuntime>, id: String) -> Result<bool, ApiError> {
    let connection = {
        let state = rt.read()?;
        state.find(&id).cloned()
    };
    if let Some(connection) = &connection {
        if !connection.may_stop_process() {
            // An externally managed DSH instance is never terminated by this app.
            return Ok(false);
        }
    }
    // `stop` returns false unless a process this app spawned is actually running.
    Ok(rt.supervisor.stop(&id))
}

#[tauri::command]
pub async fn app_info(rt: tauri::State<'_, AppRuntime>) -> Result<serde_json::Value, ApiError> {
    let dsh_home = profiles::dsh_home();
    let install = profiles::locate();
    let dsh = match &install {
        Ok(found) => Some(serde_json::json!({
            "node": found.node,
            "bin": found.bin,
            "version": found.version,
            "home": found.home,
        })),
        Err(_) => None,
    };
    let dsh_error = install.err();
    Ok(serde_json::json!({
        "appVersion": env!("CARGO_PKG_VERSION"),
        "dataDir": rt.data_dir.display().to_string(),
        "dshHome": dsh_home.display().to_string(),
        "profilesRoot": dsh_home.join("profiles").display().to_string(),
        "dsh": dsh,
        "dshError": dsh_error,
        "supervised": rt.supervisor.running_ids(),
    }))
}

/// The DSH version this app found, or `None` when no runtime is installed.
fn installed_dsh_version() -> Option<String> {
    profiles::locate().ok().and_then(|install| install.version)
}

fn pack_error(message: String) -> ApiError {
    ApiError::new("packError", message)
}

#[tauri::command]
pub async fn pack_overview(
    _rt: tauri::State<'_, AppRuntime>,
    profile: String,
) -> Result<packs::PackOverview, ApiError> {
    let version = installed_dsh_version();
    packs::overview(&profile, version.as_deref()).map_err(pack_error)
}

#[tauri::command]
pub async fn install_pack_entry(
    _rt: tauri::State<'_, AppRuntime>,
    profile: String,
    name: String,
) -> Result<packs::PackActionResult, ApiError> {
    tauri::async_runtime::spawn_blocking(move || packs::install(&profile, &name))
        .await
        .map_err(|e| ApiError::new("internal", format!("the install task stopped: {e}")))?
        .map_err(pack_error)
}

#[tauri::command]
pub async fn remove_pack_entry(
    _rt: tauri::State<'_, AppRuntime>,
    profile: String,
    name: String,
) -> Result<packs::PackActionResult, ApiError> {
    tauri::async_runtime::spawn_blocking(move || packs::remove(&profile, &name))
        .await
        .map_err(|e| ApiError::new("internal", format!("the removal task stopped: {e}")))?
        .map_err(pack_error)
}

#[tauri::command]
pub async fn apply_pack(
    _rt: tauri::State<'_, AppRuntime>,
    profile: String,
) -> Result<Vec<packs::PackActionResult>, ApiError> {
    tauri::async_runtime::spawn_blocking(move || packs::apply(&profile))
        .await
        .map_err(|e| ApiError::new("internal", format!("the pack task stopped: {e}")))?
        .map_err(pack_error)
}

/// Write the bundled manifest where the operator can read or attach it, and open that folder.
#[tauri::command]
pub async fn export_pack(rt: tauri::State<'_, AppRuntime>) -> Result<String, ApiError> {
    let dir = rt.store.dir().join("packs");
    let path = packs::export_copy(&dir).map_err(pack_error)?;
    std::process::Command::new("explorer")
        .arg(&dir)
        .spawn()
        .map_err(|e| {
            ApiError::new(
                "revealFailed",
                format!("Could not open the pack folder: {e}"),
            )
        })?;
    Ok(path.display().to_string())
}

/// Hide the manager window. Used by the in-window Ctrl+W so a keyboard-first operator can dismiss
/// the surface without leaving the tray behind.
#[tauri::command]
pub async fn hide_manager(window: tauri::WebviewWindow) -> Result<(), ApiError> {
    window.hide().map_err(|e| {
        ApiError::new(
            "windowFailed",
            format!("Could not hide the manager window: {e}"),
        )
    })
}

/// Reload the manager's own webview (development aid, also Ctrl+R inside the manager).
#[tauri::command]
pub async fn reload_manager(window: tauri::WebviewWindow) -> Result<(), ApiError> {
    window.reload().map_err(|e| {
        ApiError::new(
            "windowFailed",
            format!("Could not reload the manager window: {e}"),
        )
    })
}
