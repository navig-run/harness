//! Bounded health probes.
//!
//! A probe answers one question: *what is actually at this endpoint?* It never treats HTTP 200 as
//! proof of a DSH instance — the response has to carry the DSH boot marker — and it never follows a
//! redirect, so a proxy login page cannot masquerade as an authenticated session.

use crate::endpoint;
use crate::model::{HealthState, HealthStatus};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;
use url::Url;

/// How much of a successful response is inspected before deciding it is DSH.
const BODY_LIMIT: usize = 64 * 1024;

/// Ports worth checking when looking for an instance that is already serving.
const ATTACH_PORTS: [u16; 6] = [3080, 3000, 3082, 10484, 8080, 5173];
const STABLE_RANGE: (u16, u16) = (18400, 18499);

fn client(timeout_ms: u64) -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_millis(timeout_ms.max(500)))
        .connect_timeout(Duration::from_millis(2_500))
        // No redirect following: a single explicit exchange is the only navigation we trust.
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("navig-harness/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| format!("could not build an HTTP client: {e}"))
}

fn classify_status(status: u16, body_has_boot: bool) -> (HealthState, String) {
    match status {
        200 if body_has_boot => (HealthState::Connected, "Authenticated DSH web UI.".to_string()),
        200 => (
            HealthState::Incompatible,
            "Answered 200, but the page is not a DSH web UI.".to_string(),
        ),
        401 => (
            HealthState::AuthRequired,
            "Reachable. DSH requires a browser session; open it from a managed launch or a token URL."
                .to_string(),
        ),
        403 => (
            HealthState::Blocked,
            "Blocked by the DSH trust fence (host or origin not accepted).".to_string(),
        ),
        301 | 302 | 303 | 307 | 308 => (
            HealthState::AuthRequired,
            "Reachable, but it redirects to the login exchange.".to_string(),
        ),
        404 => (
            HealthState::Incompatible,
            "Reachable, but there is no DSH web UI at this address.".to_string(),
        ),
        500..=599 => (
            HealthState::Incompatible,
            format!("Reachable, but the server returned {status}."),
        ),
        other => (
            HealthState::Incompatible,
            format!("Reachable, but unexpected status {other}."),
        ),
    }
}

fn now() -> Option<i64> {
    Some(crate::now_ms())
}

fn classify_error(error: &reqwest::Error, timeout_ms: u64) -> HealthStatus {
    let text = format!("{error}");
    let chain = format!("{error:?}");
    let looks_tls = ["certificate", "tls", "ssl", "handshake"]
        .iter()
        .any(|needle| {
            text.to_ascii_lowercase().contains(needle)
                || chain.to_ascii_lowercase().contains(needle)
        });
    if looks_tls {
        return HealthStatus {
            state: HealthState::TlsError,
            checked_at: now(),
            detail: Some(format!("TLS validation failed: {text}")),
        };
    }
    // A failure to establish a connection is unreachable, whether the socket was refused or the
    // handshake simply never answered. "Timeout" is reserved for a request that connected but never
    // replied, because the two require different actions from the operator.
    if error.is_connect() {
        return HealthStatus {
            state: HealthState::Offline,
            checked_at: now(),
            detail: Some(format!("Could not connect within {timeout_ms} ms: {text}")),
        };
    }
    if error.is_timeout() {
        return HealthStatus {
            state: HealthState::Timeout,
            checked_at: now(),
            detail: Some(format!("Connected, but no answer within {timeout_ms} ms.")),
        };
    }
    HealthStatus {
        state: HealthState::Offline,
        checked_at: now(),
        detail: Some(format!("Could not connect: {text}")),
    }
}

/// A loopback endpoint is worth a fast reachability check before spending an HTTP timeout on it.
/// Nothing listening on this machine is "offline", not "slow": the operator has to start an
/// instance, not retry later.
fn unreachable_loopback(base: &Url) -> Option<HealthStatus> {
    if !endpoint::is_loopback(base) {
        return None;
    }
    let port = base.port_or_known_default()?;
    let address = SocketAddr::from(([127, 0, 0, 1], port));
    match TcpStream::connect_timeout(&address, Duration::from_millis(300)) {
        Ok(_) => None,
        Err(error) => Some(HealthStatus {
            state: HealthState::Offline,
            checked_at: now(),
            detail: Some(format!(
                "Nothing is listening at 127.0.0.1:{port} ({error}). Start the instance, then test again."
            )),
        }),
    }
}

/// Probe an endpoint. `token` is only used when the caller already holds a one-time token.
pub fn probe(base: &Url, token: Option<&str>, timeout_ms: u64) -> HealthStatus {
    if let Some(unreachable) = unreachable_loopback(base) {
        return unreachable;
    }
    let client = match client(timeout_ms) {
        Ok(client) => client,
        Err(detail) => {
            return HealthStatus {
                state: HealthState::Unknown,
                checked_at: now(),
                detail: Some(detail),
            }
        }
    };
    let target = match token {
        Some(value) if !value.is_empty() => endpoint::with_token(base, value),
        _ => base.clone(),
    };

    match client.get(target).header("accept", "text/html").send() {
        Ok(response) => {
            let status = response.status().as_u16();
            let mut body_has_boot = false;
            if status == 200 {
                let body = response.text().unwrap_or_default();
                let slice: String = body.chars().take(BODY_LIMIT).collect();
                body_has_boot = slice.contains("__dsh_boot__");
            }
            let (state, detail) = classify_status(status, body_has_boot);
            HealthStatus {
                state,
                checked_at: now(),
                detail: Some(detail),
            }
        }
        Err(error) => classify_error(&error, timeout_ms),
    }
}

/// A DSH instance that is already listening on this machine.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredInstance {
    pub port: u16,
    pub url: String,
    pub state: String,
    pub detail: String,
}

fn connectable(port: u16) -> bool {
    let address = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&address, Duration::from_millis(40)).is_ok()
}

/// Look for instances this app did not start. Bounded: one loopback connect per candidate port,
/// 40 ms each, and refused ports answer immediately.
pub fn discover_local_instances(timeout_ms: u64) -> Vec<DiscoveredInstance> {
    let mut ports: Vec<u16> = ATTACH_PORTS.to_vec();
    ports.extend(STABLE_RANGE.0..=STABLE_RANGE.1);
    let mut found = Vec::new();
    for port in ports {
        if !connectable(port) {
            continue;
        }
        let url = match Url::parse(&format!("http://127.0.0.1:{port}/")) {
            Ok(url) => url,
            Err(_) => continue,
        };
        let health = probe(&url, None, timeout_ms.min(1_500));
        // Only report endpoints that behave like DSH, not every listener on the box.
        if matches!(
            health.state,
            HealthState::Connected | HealthState::AuthRequired | HealthState::Blocked
        ) {
            found.push(DiscoveredInstance {
                port,
                url: endpoint::display(&url),
                state: health.state.as_key().to_string(),
                detail: health.detail.unwrap_or_default(),
            });
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_page_with_the_boot_marker_is_dsh() {
        assert_eq!(classify_status(200, true).0, HealthState::Connected);
        assert_eq!(classify_status(200, false).0, HealthState::Incompatible);
    }

    #[test]
    fn auth_and_trust_failures_are_reported_distinctly() {
        assert_eq!(classify_status(401, false).0, HealthState::AuthRequired);
        assert_eq!(classify_status(403, false).0, HealthState::Blocked);
        assert_eq!(classify_status(303, false).0, HealthState::AuthRequired);
        assert_eq!(classify_status(404, false).0, HealthState::Incompatible);
        assert_eq!(classify_status(502, false).0, HealthState::Incompatible);
    }

    #[test]
    fn a_closed_port_is_offline_not_a_timeout() {
        // Reserve a loopback port, then release it: nothing listens there any more, so the probe
        // must report an unreachable endpoint rather than a slow one.
        let port = {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            listener.local_addr().unwrap().port()
        };
        let url = Url::parse(&format!("http://127.0.0.1:{port}/")).unwrap();
        let status = probe(&url, None, 1_500);
        assert_eq!(status.state, HealthState::Offline, "{:?}", status.detail);
    }

    #[test]
    fn discovery_is_bounded_and_reports_only_real_answers() {
        // The machine may legitimately be running DSH instances, so this asserts the invariants that
        // hold either way: the scan terminates quickly and never invents an unreachable entry.
        let started = std::time::Instant::now();
        let found = discover_local_instances(300);
        assert!(
            started.elapsed() < std::time::Duration::from_secs(20),
            "the scan must stay bounded"
        );
        for instance in &found {
            assert!(instance.port > 0);
            assert!(
                matches!(
                    instance.state.as_str(),
                    "connected" | "authRequired" | "blocked"
                ),
                "discovery must not report unreachable endpoints: {:?}",
                instance.state
            );
        }
    }

    /// A real expired/untrusted certificate must read as `tlsError`, never as "offline" and never as
    /// "connected". The fixture is a throwaway self-signed certificate; the server answers with a
    /// body that would classify as `connected` if the certificate were accepted, so only TLS can
    /// make this assertion fail.
    ///
    /// Requires `node` on PATH. Where Node is missing the test prints why it did nothing, rather
    /// than passing silently as if it had verified anything.
    #[test]
    fn a_self_signed_certificate_is_reported_as_a_tls_error() {
        use std::io::{BufRead, BufReader};
        use std::process::{Command, Stdio};

        if Command::new("node").arg("--version").output().is_err() {
            eprintln!("skipping: node is not on PATH, so the TLS fixture cannot be served");
            return;
        }

        let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("https_selfsigned.mjs");
        assert!(script.exists(), "fixture missing: {}", script.display());

        let mut child = Command::new("node")
            .arg(&script)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("node must start the TLS fixture");

        let stdout = child.stdout.take().expect("stdout is piped");
        let mut line = String::new();
        BufReader::new(stdout)
            .read_line(&mut line)
            .expect("the fixture prints its port");
        let port: u16 = line
            .trim()
            .strip_prefix("listening ")
            .and_then(|value| value.parse().ok())
            .unwrap_or_else(|| panic!("unexpected fixture output: {line:?}"));

        let url = Url::parse(&format!("https://127.0.0.1:{port}/")).unwrap();
        let status = probe(&url, None, 4_000);
        let _ = child.kill();
        let _ = child.wait();

        assert_eq!(
            status.state,
            HealthState::TlsError,
            "a self-signed endpoint must be a TLS error, got {:?}: {:?}",
            status.state,
            status.detail
        );
    }
}
