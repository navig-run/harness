//! Ownership-scoped process supervision for local DSH instances.
//!
//! The ownership rule is structural, not a convention: this module is the only place that creates
//! a `RunningProcess`, so `stop` can only ever target a process this app started. An externally
//! started `dsh web` is never in the map, therefore it can never be terminated from here.
//!
//! Readiness is the documented `dsh web: <authenticated url>` line — the same signal DSH tells
//! supervisors to wait for. No fixed sleeps, no log-text guessing.

use crate::endpoint;
use crate::profiles::DshInstall;
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use url::Url;

const LOG_RING: usize = 400;
const STABLE_PORT_START: u16 = 18400;
const STABLE_PORT_END: u16 = 18499;

#[derive(Debug, Clone)]
pub struct LaunchError {
    pub code: String,
    pub message: String,
    pub log_tail: Vec<String>,
}

impl LaunchError {
    fn new(code: &str, message: impl Into<String>, logs: &Arc<Mutex<VecDeque<String>>>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
            log_tail: logs
                .lock()
                .map(|lines| lines.iter().rev().take(12).rev().cloned().collect())
                .unwrap_or_default(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct LaunchInfo {
    pub pid: u32,
    pub port: u16,
    /// Display URL without the one-time token.
    pub url: String,
}

pub struct RunningProcess {
    pub pid: u32,
    pub port: u16,
    pub url: Url,
    /// The single-use authenticated URL. Kept in memory only, never persisted, never logged.
    pub authed_url: Url,
    pub token: String,
    pub started_at: i64,
    pub logs: Arc<Mutex<VecDeque<String>>>,
    child: Child,
}

#[derive(Default)]
pub struct Supervisor {
    running: Mutex<HashMap<String, RunningProcess>>,
}

fn no_window(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    #[cfg(not(windows))]
    {
        let _ = command;
    }
}

/// Strip any `token=…` value from text that may end up in a log or the UI.
pub fn redact(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(pos) = rest.find("token=") {
        out.push_str(&rest[..pos]);
        out.push_str("token=***");
        let tail = &rest[pos + "token=".len()..];
        let end = tail
            .find(|c: char| c == '&' || c == '#' || c.is_whitespace() || c == '"' || c == '\'')
            .unwrap_or(tail.len());
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

fn port_is_free(port: u16) -> bool {
    std::net::TcpListener::bind(("127.0.0.1", port)).is_ok()
}

/// Reuse the connection's previous port when it is free, otherwise take the next free one.
///
/// A stable port keeps a browser session (and the operator's muscle memory) valid across restarts;
/// `0` would make the OS pick a different port every launch.
fn pick_port(preferred: Option<u16>) -> Option<u16> {
    if let Some(port) = preferred {
        if port != 0 && port_is_free(port) {
            return Some(port);
        }
    }
    (STABLE_PORT_START..=STABLE_PORT_END).find(|port| port_is_free(*port))
}

fn parse_ready(line: &str) -> Option<Url> {
    let rest = line.trim().strip_prefix("dsh web: ")?;
    // The line may be followed by " (LAN: http://…)".
    let candidate = rest.split_whitespace().next()?;
    Url::parse(candidate).ok()
}

fn push_log(logs: &Arc<Mutex<VecDeque<String>>>, line: String) {
    if let Ok(mut lines) = logs.lock() {
        if lines.len() >= LOG_RING {
            lines.pop_front();
        }
        lines.push_back(redact(&line));
    }
}

fn kill_tree(child: &mut Child) {
    #[cfg(windows)]
    {
        let pid = child.id().to_string();
        let mut command = Command::new("taskkill");
        command
            .args(["/PID", &pid, "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        no_window(&mut command);
        let _ = command.status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

impl Supervisor {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_running(&self, connection_id: &str) -> bool {
        self.running
            .lock()
            .map(|map| map.contains_key(connection_id))
            .unwrap_or(false)
    }

    pub fn running_ids(&self) -> Vec<String> {
        self.running
            .lock()
            .map(|map| map.keys().cloned().collect())
            .unwrap_or_default()
    }

    pub fn port(&self, connection_id: &str) -> Option<u16> {
        self.running.lock().ok()?.get(connection_id).map(|p| p.port)
    }

    /// The OS process id of a launch this app owns, for display and diagnostics.
    pub fn pid(&self, connection_id: &str) -> Option<u32> {
        self.running.lock().ok()?.get(connection_id).map(|p| p.pid)
    }

    /// When the owned process started (epoch milliseconds).
    pub fn started_at(&self, connection_id: &str) -> Option<i64> {
        self.running
            .lock()
            .ok()?
            .get(connection_id)
            .map(|p| p.started_at)
    }

    pub fn url(&self, connection_id: &str) -> Option<String> {
        self.running
            .lock()
            .ok()?
            .get(connection_id)
            .map(|p| endpoint::display(&p.url))
    }

    /// The authenticated URL for opening a webview. Never returned over IPC.
    pub fn authed_url(&self, connection_id: &str) -> Option<Url> {
        self.running
            .lock()
            .ok()?
            .get(connection_id)
            .map(|p| p.authed_url.clone())
    }

    /// The in-memory one-time token, for a probe that needs an authenticated exchange.
    pub fn token(&self, connection_id: &str) -> Option<String> {
        self.running
            .lock()
            .ok()?
            .get(connection_id)
            .map(|p| p.token.clone())
    }

    pub fn logs(&self, connection_id: &str) -> Vec<String> {
        self.running
            .lock()
            .ok()
            .and_then(|map| {
                map.get(connection_id).and_then(|p| {
                    p.logs
                        .lock()
                        .ok()
                        .map(|lines| lines.iter().cloned().collect())
                })
            })
            .unwrap_or_default()
    }

    /// Start `dsh --profile <p> --no-open --port <n> --host 127.0.0.1` and wait for readiness.
    pub fn launch(
        &self,
        connection_id: &str,
        profile: &str,
        install: &DshInstall,
        preferred_port: Option<u16>,
        timeout_ms: u64,
    ) -> Result<LaunchInfo, LaunchError> {
        let logs: Arc<Mutex<VecDeque<String>>> = Arc::new(Mutex::new(VecDeque::new()));

        if self.is_running(connection_id) {
            return Err(LaunchError::new(
                "alreadyRunning",
                "This connection is already running.",
                &logs,
            ));
        }

        let port_arg = pick_port(preferred_port).unwrap_or(0);
        push_log(
            &logs,
            format!("launch: dsh --profile {profile} --no-open --port {port_arg} --host 127.0.0.1"),
        );

        let mut command = Command::new(&install.node);
        command
            .arg(&install.bin)
            .arg("--profile")
            .arg(profile)
            .arg("--no-open")
            .arg("--port")
            .arg(port_arg.to_string())
            .arg("--host")
            .arg("127.0.0.1")
            .env("DSH_HOME", &install.home)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .stdin(Stdio::null());
        no_window(&mut command);

        let mut child = command.spawn().map_err(|e| {
            LaunchError::new("spawnFailed", format!("Could not start DSH: {e}"), &logs)
        })?;
        let pid = child.id();

        let (tx, rx) = mpsc::channel::<String>();
        if let Some(stdout) = child.stdout.take() {
            let sender = tx.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                    if sender.send(line).is_err() {
                        break;
                    }
                }
            });
        }
        if let Some(stderr) = child.stderr.take() {
            let logs = Arc::clone(&logs);
            std::thread::spawn(move || {
                for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                    push_log(&logs, format!("stderr: {line}"));
                }
            });
        }
        drop(tx);

        let deadline = Instant::now() + Duration::from_millis(timeout_ms.max(5_000));
        let mut ready: Option<Url> = None;
        while Instant::now() < deadline {
            match rx.recv_timeout(Duration::from_millis(60)) {
                Ok(line) => {
                    push_log(&logs, line.clone());
                    if let Some(url) = parse_ready(&line) {
                        ready = Some(url);
                        break;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if let Ok(Some(status)) = child.try_wait() {
                        kill_tree(&mut child);
                        return Err(LaunchError::new(
                            "exited",
                            format!("DSH exited before it was ready ({status})."),
                            &logs,
                        ));
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    let status = child.wait().ok();
                    return Err(LaunchError::new(
                        "exited",
                        match status {
                            Some(status) => {
                                format!("DSH stopped before it printed its URL ({status}).")
                            }
                            None => "DSH stopped before it printed its URL.".to_string(),
                        },
                        &logs,
                    ));
                }
            }
        }

        let ready = match ready {
            Some(url) => url,
            None => {
                kill_tree(&mut child);
                return Err(LaunchError::new(
                    "timeout",
                    format!(
                        "DSH did not report a ready web server within {}s.",
                        timeout_ms / 1000
                    ),
                    &logs,
                ));
            }
        };

        let token = ready
            .query_pairs()
            .find(|(key, _)| key == "token")
            .map(|(_, value)| value.to_string())
            .unwrap_or_default();
        if token.is_empty() {
            kill_tree(&mut child);
            return Err(LaunchError::new(
                "noToken",
                "DSH reported a URL without an access token; the window could not authenticate.",
                &logs,
            ));
        }
        let mut base = ready.clone();
        base.set_query(None);
        let port = base.port().unwrap_or(port_arg);

        push_log(
            &logs,
            format!("ready: {} (pid {pid})", endpoint::display(&base)),
        );

        // Keep draining stdout so the pipe never fills up and the child never blocks on write.
        let drain_logs = Arc::clone(&logs);
        std::thread::spawn(move || {
            for line in rx.iter() {
                push_log(&drain_logs, line);
            }
        });

        let info = LaunchInfo {
            pid,
            port,
            url: endpoint::display(&base),
        };
        let process = RunningProcess {
            pid,
            port,
            url: base,
            authed_url: ready,
            token,
            started_at: crate::now_ms(),
            logs,
            child,
        };
        if let Ok(mut map) = self.running.lock() {
            map.insert(connection_id.to_string(), process);
        }
        Ok(info)
    }

    /// Stop a process this app started. Returns false when nothing is owned under that id.
    pub fn stop(&self, connection_id: &str) -> bool {
        let process = self
            .running
            .lock()
            .ok()
            .and_then(|mut map| map.remove(connection_id));
        match process {
            Some(mut process) => {
                push_log(&process.logs, "stopping process tree".to_string());
                kill_tree(&mut process.child);
                true
            }
            None => false,
        }
    }

    /// Stop every owned process (used on quit when the operator chose that behaviour).
    pub fn stop_all(&self) -> Vec<String> {
        let ids = self.running_ids();
        for id in &ids {
            self.stop(id);
        }
        ids
    }

    /// Report owned processes whose OS process is already gone, and forget them.
    pub fn reap(&self) -> Vec<String> {
        let mut dead = Vec::new();
        if let Ok(mut map) = self.running.lock() {
            map.retain(|id, process| match process.child.try_wait() {
                Ok(Some(_)) => {
                    dead.push(id.clone());
                    false
                }
                Ok(None) => true,
                Err(_) => false,
            });
        }
        dead
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redaction_hides_every_token_value() {
        let line = "dsh web: http://127.0.0.1:52154/?token=abcDEF-123_xyz";
        assert_eq!(redact(line), "dsh web: http://127.0.0.1:52154/?token=***");
        assert_eq!(
            redact("GET /?token=abc&x=1 done"),
            "GET /?token=***&x=1 done"
        );
        assert_eq!(redact("no secrets here"), "no secrets here");
        assert_eq!(redact("token="), "token=***");
    }

    #[test]
    fn readiness_line_parses_to_the_authenticated_url() {
        let url = parse_ready("dsh web: http://127.0.0.1:52154/?token=abc123").unwrap();
        assert_eq!(url.port(), Some(52154));
        assert_eq!(url.query(), Some("token=abc123"));
        // The LAN suffix is tolerated.
        let lan =
            parse_ready("dsh web: http://127.0.0.1:8080/?token=x (LAN: http://10.0.0.2:8080/)")
                .unwrap();
        assert_eq!(lan.port(), Some(8080));
        assert!(parse_ready("dsh web authentication required").is_none());
        assert!(parse_ready("launch: dsh --profile web").is_none());
        assert!(parse_ready("dsh web: opening the default browser").is_none());
    }

    #[test]
    fn nothing_is_owned_before_a_launch() {
        let supervisor = Supervisor::new();
        assert!(!supervisor.is_running("nope"));
        assert!(supervisor.authed_url("nope").is_none());
        assert!(
            !supervisor.stop("nope"),
            "stop must never touch unowned processes"
        );
    }

    #[test]
    fn port_picking_avoids_a_taken_port_and_prefers_a_free_one() {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let busy = listener.local_addr().unwrap().port();
        assert_ne!(
            pick_port(Some(busy)),
            Some(busy),
            "a port somebody is listening on must not be reused"
        );
        drop(listener);
        assert_eq!(
            pick_port(Some(busy)),
            Some(busy),
            "a free preferred port is reused"
        );
        let chosen = pick_port(None).expect("a stable port in range");
        assert!((STABLE_PORT_START..=STABLE_PORT_END).contains(&chosen));
    }
}
