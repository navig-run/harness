//! Endpoint normalisation and validation.
//!
//! A connection endpoint accepts a bare hostname, IPv4, IPv6 literal, `host:port`, or a full URL.
//! Everything is normalised through `url::Url` so the rest of the app only ever sees one shape.
//! Three rules matter for security:
//!
//! * only `http` and `https` are accepted (no `file:`, `javascript:`, `data:`, custom app schemes);
//! * credentials are never accepted inside the URL, because the URL is persisted;
//! * a `?token=…` one-time access token is *extracted*, never stored with the endpoint.

use serde::{Deserialize, Serialize};
use std::net::IpAddr;
use url::{Host, Url};

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedEndpoint {
    pub url: Url,
    /// Present when the operator pasted the authenticated URL printed by `dsh web`.
    pub access_token: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EndpointError {
    pub code: String,
    pub message: String,
}

impl EndpointError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
        }
    }
}

impl std::fmt::Display for EndpointError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for EndpointError {}

/// Schemes that must never reach a WebView.
const DENIED_SCHEMES: [&str; 9] = [
    "javascript:",
    "data:",
    "file:",
    "vbscript:",
    "about:",
    "blob:",
    "ms-settings:",
    "ms-appx:",
    "shell:",
];

fn looks_loopback(text: &str) -> bool {
    let host_port = text.split(['/', '?', '#']).next().unwrap_or(text);
    let host = host_port.trim();
    let host = host.rsplit('@').next().unwrap_or(host);
    let lower = host.to_ascii_lowercase();
    lower == "localhost"
        || lower.starts_with("localhost:")
        || lower.starts_with("127.")
        || lower.starts_with("[::1]")
        || lower == "::1"
        || lower.starts_with("0.0.0.0")
}

/// Parse and normalise an endpoint typed by the operator.
pub fn parse(input: &str) -> Result<ParsedEndpoint, EndpointError> {
    let raw = input.trim();
    if raw.is_empty() {
        return Err(EndpointError::new("empty", "Enter a host or URL."));
    }
    if raw.chars().any(|c| c.is_control()) {
        return Err(EndpointError::new(
            "invalidUrl",
            "The URL contains control characters.",
        ));
    }
    let lower = raw.to_ascii_lowercase();
    if let Some(scheme) = DENIED_SCHEMES.iter().find(|s| lower.starts_with(**s)) {
        return Err(EndpointError::new(
            "unsafeScheme",
            format!(
                "The `{}` scheme is not allowed.",
                scheme.trim_end_matches(':')
            ),
        ));
    }

    let candidate = if raw.contains("://") {
        raw.to_string()
    } else if looks_loopback(raw) {
        format!("http://{raw}")
    } else {
        format!("https://{raw}")
    };

    let mut url = Url::parse(&candidate).map_err(|e| {
        EndpointError::new(
            "invalidUrl",
            format!("That is not a usable URL ({}).", short_reason(&e)),
        )
    })?;

    if !matches!(url.scheme(), "http" | "https") {
        return Err(EndpointError::new(
            "unsafeScheme",
            format!("Only http and https are supported, not `{}`.", url.scheme()),
        ));
    }
    if url.host_str().is_none() {
        return Err(EndpointError::new("invalidUrl", "The URL has no host."));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(EndpointError::new(
            "credentialsInUrl",
            "Remove the credentials from the URL; this app never stores them there.",
        ));
    }

    let mut access_token = None;
    let mut foreign_params = Vec::new();
    for (key, value) in url.query_pairs() {
        if key == "token" {
            access_token = Some(value.to_string());
        } else {
            foreign_params.push(key.to_string());
        }
    }
    if !foreign_params.is_empty() {
        return Err(EndpointError::new(
            "unsupportedQuery",
            format!(
                "Query parameters ({}) are not part of a DSH endpoint; only `?token=` is read.",
                foreign_params.join(", ")
            ),
        ));
    }
    url.set_query(None);
    url.set_fragment(None);
    if url.path().is_empty() {
        url.set_path("/");
    }
    if !url.path().ends_with('/') && !url.path().contains('.') {
        let mut path = url.path().to_string();
        path.push('/');
        url.set_path(&path);
    }

    Ok(ParsedEndpoint { url, access_token })
}

fn short_reason(error: &url::ParseError) -> String {
    match error {
        url::ParseError::EmptyHost => "no host".to_string(),
        url::ParseError::InvalidPort => "invalid port".to_string(),
        url::ParseError::InvalidIpv4Address => "invalid IPv4 address".to_string(),
        url::ParseError::InvalidIpv6Address => "invalid IPv6 address".to_string(),
        url::ParseError::InvalidDomainCharacter => "invalid character in the host".to_string(),
        url::ParseError::RelativeUrlWithoutBase => "missing scheme".to_string(),
        other => other.to_string(),
    }
}

/// `host:port` with the scheme default filled in — the same authority DSH derives from its
/// `Host` header, and therefore the audience its browser cookie is bound to.
pub fn authority(url: &Url) -> String {
    let host = match url.host() {
        Some(Host::Ipv6(addr)) => format!("[{addr}]"),
        _ => url.host_str().unwrap_or_default().to_string(),
    };
    let port = url.port_or_known_default().unwrap_or(0);
    format!("{host}:{port}")
}

pub fn is_loopback(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(domain)) => domain.eq_ignore_ascii_case("localhost"),
        Some(Host::Ipv4(addr)) => IpAddr::V4(addr).is_loopback(),
        Some(Host::Ipv6(addr)) => IpAddr::V6(addr).is_loopback(),
        None => false,
    }
}

/// True when `candidate` is the same authority as `allowed` (scheme included), which is what a
/// DSH webview is permitted to navigate to.
pub fn same_origin(candidate: &Url, allowed: &Url) -> bool {
    candidate.scheme() == allowed.scheme() && authority(candidate) == authority(allowed)
}

/// Build the one-time authenticated URL. Never persisted, never logged.
pub fn with_token(base: &Url, token: &str) -> Url {
    let mut url = base.clone();
    url.query_pairs_mut().append_pair("token", token);
    url
}

/// A display form that never carries a query string.
pub fn display(url: &Url) -> String {
    let mut clone = url.clone();
    clone.set_query(None);
    clone.set_fragment(None);
    clone.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_bare_host_defaults_to_http() {
        let parsed = parse("127.0.0.1:8080").unwrap();
        assert_eq!(parsed.url.as_str(), "http://127.0.0.1:8080/");
        assert!(is_loopback(&parsed.url));
        assert_eq!(authority(&parsed.url), "127.0.0.1:8080");
    }

    #[test]
    fn localhost_and_ipv6_are_loopback() {
        assert_eq!(
            parse("localhost:4096").unwrap().url.as_str(),
            "http://localhost:4096/"
        );
        let v6 = parse("[::1]:7000").unwrap();
        assert_eq!(v6.url.as_str(), "http://[::1]:7000/");
        assert!(is_loopback(&v6.url));
        assert_eq!(authority(&v6.url), "[::1]:7000");
    }

    #[test]
    fn public_host_defaults_to_https_and_keeps_path() {
        let parsed = parse("code.miztizm.com").unwrap();
        assert_eq!(parsed.url.as_str(), "https://code.miztizm.com/");
        let with_path = parse("https://example.com/dsh").unwrap();
        assert_eq!(with_path.url.as_str(), "https://example.com/dsh/");
        assert!(!is_loopback(&with_path.url));
    }

    #[test]
    fn default_port_is_filled_into_the_authority() {
        let url = parse("https://example.com").unwrap().url;
        assert_eq!(authority(&url), "example.com:443");
        let http = parse("http://example.com").unwrap().url;
        assert_eq!(authority(&http), "example.com:80");
    }

    #[test]
    fn one_time_token_is_extracted_and_never_kept_in_the_endpoint() {
        let parsed = parse("http://127.0.0.1:52154/?token=abcDEF123").unwrap();
        assert_eq!(parsed.access_token.as_deref(), Some("abcDEF123"));
        assert_eq!(parsed.url.as_str(), "http://127.0.0.1:52154/");
        assert_eq!(display(&parsed.url), "http://127.0.0.1:52154/");
    }

    #[test]
    fn foreign_query_parameters_are_refused_rather_than_silently_dropped() {
        let err = parse("https://example.com/?foo=1").unwrap_err();
        assert_eq!(err.code, "unsupportedQuery");
    }

    #[test]
    fn dangerous_schemes_are_refused() {
        for input in [
            "javascript:alert(1)",
            "JavaScript:alert(1)",
            "file:///C:/Windows/System32/cmd.exe",
            "data:text/html,<script>alert(1)</script>",
            "vbscript:msgbox(1)",
            "ms-settings:privacy",
            "shell:startup",
        ] {
            let err = parse(input).unwrap_err();
            assert_eq!(err.code, "unsafeScheme", "input: {input}");
        }
    }

    #[test]
    fn credentials_inside_a_url_are_refused() {
        let err = parse("https://user:pass@example.com/").unwrap_err();
        assert_eq!(err.code, "credentialsInUrl");
    }

    #[test]
    fn empty_and_malformed_input_is_refused() {
        assert_eq!(parse("   ").unwrap_err().code, "empty");
        assert_eq!(parse("http://").unwrap_err().code, "invalidUrl");
        assert_eq!(
            parse("https://exa mple.com").unwrap_err().code,
            "invalidUrl"
        );
    }

    #[test]
    fn fragment_is_dropped() {
        let parsed = parse("https://example.com/#/x").unwrap();
        assert_eq!(parsed.url.as_str(), "https://example.com/");
    }

    #[test]
    fn same_origin_is_authority_exact() {
        let a = parse("http://127.0.0.1:52154/").unwrap().url;
        let b = parse("http://127.0.0.1:52154/api/state").unwrap().url;
        let c = parse("http://127.0.0.1:52155/").unwrap().url;
        let d = parse("https://127.0.0.1:52154/").unwrap().url;
        assert!(same_origin(&b, &a));
        assert!(!same_origin(&c, &a));
        assert!(!same_origin(&d, &a));
    }

    #[test]
    fn token_url_carries_the_token_without_persisting_it() {
        let base = parse("http://127.0.0.1:52222/").unwrap().url;
        let authed = with_token(&base, "tok");
        assert_eq!(authed.as_str(), "http://127.0.0.1:52222/?token=tok");
        assert_eq!(base.as_str(), "http://127.0.0.1:52222/");
    }
}
