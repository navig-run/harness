# Security

## Threat model

| # | Threat | Where it would bite | Mitigation in this codebase |
|---|---|---|---|
| T1 | A remote DSH page (or anything it loads) calls a Tauri command | IPC from a DSH window | Capability file grants nothing to labels matching `dsh-*`; only `main` has `core:default`. Tauri's ACL refuses unknown windows, so the commands are unreachable regardless of page content |
| T2 | A page navigates to a hostile origin, or opens a popup that inherits privileges | `on_navigation` / `on_new_window` | `on_navigation` accepts only the same origin (`endpoint::same_origin`, scheme + host + port); `on_new_window` returns `NewWindowResponse::Deny` |
| T3 | A crafted connection endpoint smuggles a non-HTTP scheme or credentials | `endpoint::parse` | Denied schemes: `javascript`, `data`, `file`, `vbscript`, `about`, `blob`, `ms-settings`, `ms-appx`, `shell`. Userinfo rejected, control characters rejected, only a `token` query parameter accepted (and stripped) |
| T4 | Shell injection through a profile name or endpoint | process spawn | No shell anywhere: `Command::new(node).arg(bin).arg("--profile").arg(profile)…`; profile names are validated (`[a-z0-9_-]`, ≤48, `navig-harness-` prefix) and always come from discovery or a slugified label |
| T5 | The one-time DSH token is logged, persisted or shown | supervisor, store, UI | Captured line is redacted (`token=***`) before it enters the ring buffer; the token lives in `AppRuntime::pending_tokens` only and is dropped right after the window is built; stored endpoints never keep a query; `displayEndpoint()` strips userinfo/query for every rendered URL |
| T6 | One DSH instance's cookie is replayed against another | WebView2 storage | One `data_directory` per connection — separate jars. Two loopback instances cannot read each other's `dsh-auth-*` cookies |
| T7 | A stale or malicious window record triggers a reopen of something unexpected | restore | Records only carry a label, a connection id and geometry; restore re-resolves the URL through the connection (never from the record) and skips unknown connections |
| T8 | The app kills a process it does not own | Windows list, exit hook, delete connection | `Supervisor::stop` returns `false` unless that connection was launched by this process; `may_stop_process()` is true only for `localManaged`; the exit hook calls `stop_all()` which iterates the supervisor's own map |
| T9 | A local DSH is exposed to the network | launch arguments | `--host 127.0.0.1` is always passed; DSH itself refuses `0.0.0.0` |
| T10 | TLS is silently weakened to make a connection work | `probe`, WebView2 | `reqwest` is built without `danger_accept_invalid_certs`; certificate failures (`certificate`, `tls`, `ssl`, `handshake`) classify as `tlsError` and are shown verbatim. There is no "ignore certificate" setting |
| T11 | Secrets leak through diagnostics or logs | Settings diagnostics, pack logs | Diagnostics contain version, paths, profiles and supervised pids only; pack logs come from the DSH CLI and are tails of its own output (the CLI does not print session cookies) |
| T12 | Aggressive polling degrades a remote instance | health | No timer polling: health is set by an explicit Test/Connect and by the UI's window-focus refresh; `probeTimeoutMs` is clamped 500–15000 ms |
| T13 | A malicious pack manifest redirects installs elsewhere | `packs.rs` | The manifest is compiled into the binary (`include_str!`), `schemaVersion` must be ≤1, a newer manifest is refused, entries must exist in the manifest, and writes are refused unless the profile name starts with `navig-harness-` |
| T14 | Private or non-redistributable plugins are shipped | pack manifest | `redistributable` is per entry; the default pack contains only published npm packages with permissive licences; `@local/*`, `UNLICENSED` and private packages are excluded (see `audit/audit-report.md`) |

## Verified properties

These were checked by running the product, not by reading it:

1. **Privileged IPC unreachable from a DSH window.** The generated capability set contains one capability, scoped to window `main`; DSH windows are created with labels `dsh-<uuid>` and therefore match no capability. Windows' own titles confirmed two distinct top-level windows ("NAVIG Harness", "web — NAVIG Harness") for the same process.
2. **Managed launch binds loopback.** Observed command line: `node …\lib\bin.js --profile web --no-open --port 18400 --host 127.0.0.1`, listener on `127.0.0.1:18400`.
3. **Per-connection isolation exists on disk.** `%APPDATA%\run.navig.harness\sessions\11111111-1111-4111-8111-111111111111\EBWebView\…` was created for exactly one connection.
4. **Ownership is structural.** `Supervisor::stop()` is unit-tested to return `false` for a connection that was never launched.
5. **Token redaction.** Unit test asserts that `dsh web: http://127.0.0.1:1/?token=SECRET` is stored as `token=***`, and that a line without a URL is not treated as readiness.
6. **Endpoint policy.** Unit tests reject `javascript:`, `data:`, `file:`, credentials in the URL and foreign query parameters; assert `http://` for bare loopback and `https://` for anything else; assert `same_origin` ignores path and query.
7. **Recovery cannot destroy state.** Unit tests cover corrupt JSON → quarantine, future schema → quarantine and refuse, and `.bak` fallback.

## Not verified (honest gaps)

- **Cross-instance cookie replay was not attempted** as an attack; the isolation requirement is met by construction (separate data directories) and observed on disk, but no test tries to read instance A's cookie from instance B's window. A `WebView2` jar cannot be inspected while it is open (the SQLite file is locked), so such a test would need a page-level probe inside two windows.
- **`cargo-deny` / full transitive licence scan** is not wired in. Direct dependencies were audited by hand (`THIRD-PARTY.md`); transitive crates were not enumerated.
- **No fuzzing** of `endpoint::parse` beyond the fixed unit cases.
- **Remote TLS** was not exercised against a broken certificate. The classification path exists and is unit-tested by string match, not by a live MITM.

## Reporting

Open an issue with a reproduction and the `appVersion` from Settings → Diagnostics. Never paste a `?token=` URL into an issue.
