# Audit — NAVIG Harness (2026-10-26)

Scope: the DSH Switch prototype, the installed DeepSeek Harness runtime, the NAVIG DSH
ecosystem, and the licences/publication surface. Everything below was read from the machine on
2026-10-26; nothing was assumed from earlier conversations.

## 1. Audited sources and versions

| Source | Location | Version / state |
| --- | --- | --- |
| DSH Switch prototype | `C:\Users\subdose\.navig\spaces\homelab-space\repos\dsh-switch` | 0.1.0, vanilla JS frontend, 284 lines Rust; untracked inside the `homelab-space` repo (branch `master`, **no remotes**, no history of its own) |
| DeepSeek Harness CLI | `C:\Program Files\nvm4w\nodejs\node_modules\@deepseek-ai\dsh` | `@deepseek-ai/dsh` **0.2.0-rc.2**, MIT |
| DSH web app | `…\@deepseek-ai\dsh-web-app` | 0.2.0-rc.2, MIT |
| DSH browser auth | `…\@deepseek-ai\dsh-client-connection\lib\index.js` | 0.2.0-rc.2 |
| DSH profile boot | `…\@deepseek-ai\dsh-app-boot\lib\index.js` | 0.2.0-rc.2 |
| Node / pnpm / npm | `node v24.11.1`, `pnpm 9.15.4`, `npm 11.6.2` | |
| Rust toolchain | `rustc 1.94.0`, `x86_64-pc-windows-msvc` | |
| Tauri crates on disk | registry | tauri 2.12.5, tauri-build 2.7.4, tauri-plugin-global-shortcut 2.4.0, reqwest 0.13.5 |
| NAVIG DSH plugins | `~/.navig/spaces/dev-space/tooling/{dsh-plugins,plugins}` | see §3 |
| NAVIG distribution assets | `E:\projects\apps\navig\packaging\dsh` | `@local/navig-mcp` 1.0.0, Apache-2.0 |

Upstream npm `@deepseek-ai/dsh` latest is **0.2.1-rc.2** (published 2026-10-17); the machine runs
**0.2.0-rc.2** (published 2026-09-29). The app therefore discovers the installed version at
runtime and never hard-pins it.

## 2. What the prototype already does (preserved behaviour)

* Detects a local `dsh web` instance: `netstat -ano -p tcp` LISTENING rows on `127.0.0.1` filtered to
  harness-looking process names, plus a probe of `[10484, 3082, 3080, 3000]`.
* Probes with a raw TCP `GET /` and accepts any body containing `dsh web authentication required`,
  `__dsh_boot__` or `deepseek harness` — the same three signals this rewrite formalises.
* Opens Local in the user's Chrome/Edge with `--app=<url>` and Remote at
  `https://code.miztizm.com/?app=dsh`.
* Remembers `last` / `lastUrl` in `%LOCALAPPDATA%\dsh-switch\config.json`; supports
  `dsh-switch.exe --open=local|remote` with exit 0/2.

Why it launched a browser instead of embedding: `dsh web` answers `401 dsh web authentication
required` to any request without the browser cookie, so an empty WebView2 cookie jar can only ever
render 401. **That is solved here** (§4) by supervising the launch and exchanging the printed
one-time token inside the app's own WebView2 profile, which is what makes native windows possible.

Nothing in the prototype is reusable as a module (single `lib.rs`, no tests); its *behaviour* is
the baseline this rewrite must not lose.

## 3. NAVIG ecosystem — what is reusable, what must stay out

| Item | State | Verdict |
| --- | --- | --- |
| `@local/navig-pack` (bundle, 14 `link:C:/Users/…` deps) | operational in `desktop` | **not redistributable** (no LICENSE file, `@local`, absolute machine paths) |
| `@local/navig-atlas` (host+client) | operational, 10 test files | **not redistributable** (private, no licence) |
| `dsh-project-command` 0.5.0 (running 0.4.1) | operational | **not redistributable** (`UNLICENSED`) |
| `@local/navig-mcp` 1.0.0 | operational (15 MCP tools) | Apache-2.0 but `@local` scope, unpublished |
| `dsh-profile-manager` (+ `@dsh-profile-manager/core` 0.2.0) | local patch, peer range excludes 0.2.x | reusable **design**, not a dependency |
| `dsh-profile-studio` | not installed, peers pin 0.1.0-rc.6 | incompatible with 0.2.0-rc.2 |
| `dsh-profile-bridge` 0.2.0 | operational in 3 profiles | MIT, GitHub-only; irrelevant to this app's mechanism |

Findings that shaped the design:

1. **No reusable remote endpoint registry exists** anywhere in the ecosystem (the only
   instance manager, `@dsh-profile-manager/core`, models local ports and has never launched an
   instance on this machine — no `runtime.yaml`). The Connection Manager is therefore new work, not
   a duplicate.
2. **Plugin-pack install/verify/rollback does exist** as a whole-profile artifact: write
   `package.json` + `cordis.patch.yml` + `pnpm-workspace.yaml`, run `dsh plugin --profile <n>
   install`, verify with `dsh --profile <n> --dump-config`, archive the pre-image and restore it on
   failure. NAVIG Harness adopts that design (archive → write → install → verify → rollback) instead
   of inventing a package installer.
3. **No per-plugin required/optional set with semver pins exists** — the pack manifest is new work.
4. Private NAVIG plugin code cannot ship in a public release. The bundled pack therefore contains
   **references only**, and private entries are marked `visibility: private` and are never
   downloaded by this app.

## 4. Verified runtime contract

### Launch

`dsh <name>` is shorthand for `dsh --profile <name>`; the first token the launcher does not
recognise starts the app arguments. The verified managed launch is:

```
node <…\@deepseek-ai\dsh\lib\bin.js> --profile <name> --no-open --port <n|0> --host 127.0.0.1
```

`web` in `dsh web` is the **profile name, not a subcommand** — passing `web` as an app argument
fails with `error: too many arguments. Expected 0 arguments but got 1: web.` (measured).

Readiness is exactly one stdout line, printed only after the loader tree settles and the startup
audit passes:

```
dsh web: http://127.0.0.1:<port>/?token=<43-char base64url>
```

Measured on a disposable `DSH_HOME` (profile `probe` = `dsh-base` + `dsh-web-app`, no
`node_modules`): boot → line above in stdout, nothing on stderr; `GET /` → `401` with body
`dsh web authentication required; reopen the URL printed by dsh web.`; `GET /?token=…` → `303
Location: ./` plus `Set-Cookie: dsh-auth-<base64url(sha256(authority))>=v1.…; Max-Age=2592000;
Path=/; Expires=…; HttpOnly; SameSite=Strict`; `GET /` with that cookie → `200` (34,782 bytes,
contains `__dsh_boot__`); a wrong token → `401`. The whole tree exits on `taskkill /T /F`.

Consequences for the app:

* The token is **per process** and the cookie is **bound to `host:port`**. A stable port per
  connection therefore keeps the cookie valid across app restarts; `--port 0` does not.
* The token must never be persisted or logged; the app exchanges it once inside the connection's
  own WebView2 profile and keeps only the resulting cookie.

### Profiles

`$DSH_HOME/profiles/<name>/{package.json, cordis.patch.yml, cordis.yml, pnpm-workspace.yaml}`;
`package.json` carries `dsh.profile.bundles`, and **web capability = the bundle list contains
`@deepseek-ai/dsh-web-app`**. Present here: web-capable `web`, `navig`, `lab`, `playground`,
`desktop`; not web-capable `headless`, `acp`, `sdk`.

`dsh plugin --profile <new>` initialises a profile from `PROFILE_TEMPLATES[name]` or, for an
unknown name, from `DEFAULT_PROFILE_BUNDLES = ["@deepseek-ai/dsh-base"]` — i.e. **not web-capable**.
`initProfile` never overwrites an existing `package.json`/`cordis.patch.yml`. A custom web profile is
therefore authored by writing the documented files and verified with
`dsh --profile <name> --dump-default-config` (measured: exit 0, 1259 lines) — no boot required.

The `desktop` profile is refused by the CLI (`profile "desktop" is managed exclusively by the
Electron application`); it is listed read-only and can never be launched.

### Security contract

* Trust fence before auth: `Host` must be loopback or an explicit `--trusted-host`; a mismatched
  `Origin` or `sec-fetch-site: cross-site` is `403`; `--host 0.0.0.0` is refused at startup.
* Cookie name and signed audience are derived from the request authority; the cookie is `HttpOnly`,
  `SameSite=Strict`, 30 days, deliberately **not** `Secure` (loopback HTTP transport).
* Static assets are public; `/api` requires the cookie; there is no logout operation.

## 5. Missing requirements (the work this rewrite adds)

1. Persistent, validated connection registry (all four connection types) with health classification.
2. Supervised local process ownership: launch, readiness, stable/allocated port, stop-only-what-we-started.
3. Profile discovery + managed profile creation + verification, without touching existing profiles.
4. Native multi-window manager with **per-connection WebView2 data directories** (cookie isolation).
5. Window restore and geometry persistence.
6. Quick switcher and in-app shortcut routing.
7. Versioned plugin pack manifest with compatibility checks, install/verify/rollback and a private-entry
   guard.
8. Atomic versioned state store with legacy `dsh-switch` import and corruption recovery.
9. Original NAVIG visual identity (the prototype ships the stock Tauri logo).
10. Tests, CI, packaging and documentation.

## 6. Security and compatibility risks carried forward

* **Remote DSH is a code-execution surface.** A remote instance is only reachable through the trust
  fence, so the app treats any non-loopback endpoint as untrusted: it validates the URL, denies
  navigation off the connection's authority, and grants the DSH webview **no Tauri IPC permission**
  (the capability file names the manager window only).
* Cookies for `127.0.0.1` are not port-scoped, so a shared WebView2 profile would hand every loopback
  instance the raw cookie of every other. Per-connection `data_directory` is the isolation boundary.
* `dsh web` cookies are not `Secure` by design; the app never claims TLS for loopback.
* Peer-range trap: `>=0.2.0-rc.1 <0.3.0-0` and `^0.2.0-rc.2` match 0.2.0-rc.2 but **not**
  0.2.1-rc.2 under npm's prerelease rule. Compatibility results are reported against the installed
  version, never "latest".
* Tokens are short-lived; the app keeps them in memory only and never writes an access URL to disk.
* A hard process stop is the only reliable stop for a windowless node tree; the app restricts it to
  pids it started and records the intent in its state file.

## 7. Bounded architecture (within confirmed scope B)

```
src-tauri/src/
  model.rs      types + schema version (state.json)
  endpoint.rs   URL normalisation/validation, error classification
  store.rs      atomic save, backup, corruption recovery, legacy import
  profiles.rs   discovery, web-capability, managed creation, verification
  runtime.rs    locate node + dsh bin.js, read installed version
  supervisor.rs owned-process launch/readiness/stop
  probe.rs      bounded health probe -> HealthState
  windows.rs    per-connection webview windows, data_directory, restore
  commands.rs   the IPC surface (validated, manager window only)
src/            React UI: Connections, Profiles, Windows, Packs, Settings, Quick Switcher
packs/navig-default/pack.json   versioned manifest (references only)
docs/           this audit, architecture, user guides, security
```

## 8. Test strategy

* **Rust unit tests** (`cargo test`): endpoint normalisation and rejection, registry CRUD and
  schema migration, state round-trip/atomic write/corruption recovery, profile discovery and
  web-capability, error classification from HTTP status/body, redaction of `token=`.
* **Rust integration tests** (ignored by default, run explicitly): boot the disposable
  `probe` profile on `--port 0`, assert the readiness line, the 401 → 303 → 200 cookie exchange and
  that stopping removes only the owned pid.
* **Frontend tests** (`vitest`): fuzzy matching, shortcut routing, status label mapping, form
  validation.
* **Build verification**: `tsc --noEmit`, `vite build`, `cargo fmt --check`, `cargo clippy`,
  `cargo test`, `tauri build` (NSIS).

## 9. What was built, and how it was verified

The implementation that follows this audit is recorded in `docs/ARCHITECTURE.md`, its threat model in
`docs/SECURITY.md`, and the measurements (test counts, a real managed launch, the release installer, and
the defects the runs exposed) in `docs/VERIFICATION.md`. Two design points changed after measurement and are
noted there rather than quietly corrected: managed launches are pinned to loopback with `--host 127.0.0.1`,
and a connection's stable port is what keeps its `host:port`-bound cookie valid across restarts.
