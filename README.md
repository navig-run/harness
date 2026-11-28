# NAVIG Harness

A desktop manager for [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness) (DSH) instances — local and remote — in one window-switching app for Windows.

NAVIG Harness keeps a registry of DSH endpoints, starts and supervises the local DSH profiles you ask it to start, opens each instance in its own native window with its own cookie jar, and optionally installs a curated, versioned plugin pack into a dedicated DSH profile. It is a *manager*: sessions, agents, tools, plugins and model providers stay inside DSH.

- Not an official DeepSeek product, and not affiliated with DeepSeek.
- Independent of NAVIG Brain, OUTPOST or any NAVIG server. Connect Mode needs nothing but a reachable DSH.
- Windows 10/11 x64. Built with Tauri v2 (Rust) and React + TypeScript.

| | |
|---|---|
| Version | 0.1.0 |
| DSH compatibility | `>=0.2.0-rc.2, <0.3.0-0` (verified against 0.2.0-rc.2) |
| Licence | MIT |
| Data directory | `%APPDATA%\run.navig.harness` |

![The manager window](artifacts/verification/manager-restored.png)

The same run, with an owned DSH instance open in its own native window (authenticated through the one-time token exchange, session restored after an app restart):

![A managed DSH instance in its own window](artifacts/verification/dsh-window-restored.png)

`Ctrl+K` searches connections, open windows and profiles in one list, with each connection's real health:

![The Quick Switcher](artifacts/verification/quick-switcher.png)

## What actually works

Everything in this list was exercised on a real machine against a real DSH 0.2.0-rc.2 install.

- **Connection registry** — add, edit, duplicate, delete, pin, set default, tag, persist. Four kinds: Local Managed, Local Existing, Remote Direct, Remote Tunnel.
- **Managed launch** — starts `node <dsh bin> --profile <name> --no-open --port <port> --host 127.0.0.1` with typed arguments, waits for the documented `dsh web: <url>?token=…` readiness line, exchanges that one-time token for the browser cookie inside the connection's own WebView2 profile, and never logs or stores the token.
- **Ownership** — NAVIG Harness stops only process trees it spawned. `stop_managed` refuses anything else structurally, and closing a window never stops a server (local or remote).
- **Native windows** — several windows per connection, several connections at once, geometry remembered and restored after a restart, focus-existing or always-new behaviour per connection.
- **Session isolation** — one WebView2 data directory per *connection* (`sessions/<connection-id>`), so two loopback DSH instances cannot read each other's `dsh-auth-*` cookies. Windows of the same connection intentionally share a jar.
- **Local profile manager** — discovers `$DSH_HOME/profiles/*`, marks web-capable vs non-web, refuses to launch the Electron-managed `desktop` profile, creates managed profiles with the documented bundle contract and verifies them with `--dump-default-config`.
- **Quick Switcher** — `Ctrl+K`, fuzzy over connections, profiles and open windows.
- **Plugin pack** — `packs/navig-default/pack.json` compiled into the binary, installed through the upstream `dsh plugin --profile … add` CLI into managed profiles only, with a version range check and a written plugin log.
- **Recovery** — atomic `state.json` writes with a `.bak` copy, quarantine of unreadable or future-schema files, one-time import of the retired DSH Switch config, stale window records pruned.

## What it deliberately does not do

- No agent runtime, no session store, no duplicate of DSH's own plugin manager UI semantics when the upstream CLI can do the job.
- No remote privileged execution: no shell over a connection, no remote profile management, no remote process control. Remote Direct and Remote Tunnel only *open a URL*.
- No certificate bypass. A TLS problem is reported as `tlsError`, never papered over.
- No exposure of the local DSH server: managed launches bind `127.0.0.1` only (`--host 0.0.0.0` is refused by DSH itself).
- No automatic authentication sharing between unrelated instances.
- No macOS or Linux artefacts in this release.

## Install

Download the NSIS installer from the releases page and run it. It installs per-user, adds a Start-menu shortcut, and needs the WebView2 runtime (present on Windows 11 and on updated Windows 10).

Requirements for the features that manage DSH:

- Node.js and the `@deepseek-ai/dsh` CLI installed (`npm i -g @deepseek-ai/dsh`). The build is developed on Node 24.11.1; CI runs Node 22.
- At least one web-capable DSH profile. `dsh plugin --profile web …` or the stock `web` profile both work.

NAVIG Harness finds the CLI in this order: `NAVIG_HARNESS_DSH_BIN`, the directory of the Node executable on `PATH`, `%APPDATA%\npm`, `%ProgramFiles%\nodejs`, `C:\Program Files\nvm4w\nodejs`. The Settings view shows which binary was found and which `$DSH_HOME` is in use.

## First run

1. **Profiles** — confirm the DSH runtime was found, then press **Start** on a web-capable profile. The app creates one Local Managed connection for it the first time and reuses it afterwards.
2. **Connections** — for anything already running, use **Local Existing** with a loopback URL, or **Remote Direct** with an `https://` endpoint. If the instance printed a one-time login URL, paste the whole URL including `?token=…`: the token is used once for the cookie exchange and is not persisted.
3. **Switch** — `Ctrl+K`, type a few characters, Enter.

## Keyboard

| Shortcut | Action |
|---|---|
| `Ctrl+K` | Quick Switcher |
| `Ctrl+Shift+N` | New window for the current connection |
| `Ctrl+1` … `Ctrl+9` | Switch to that favourite (or that row) |
| `Ctrl+W` | Hide the manager window (stays in the tray) |
| `Ctrl+R` | Reload the manager window |
| `Ctrl+Alt+Space` | Global: show the manager (configurable in Settings) |

Shortcuts are window-scoped, so DSH's own key bindings keep working inside DSH windows.

## Security posture

- The Tauri capability file grants IPC only to the window label `main`. DSH windows (`dsh-*`) have no capability at all, so a remote page cannot reach a single privileged command even if it were injected into the page.
- Every navigation is checked against the connection's origin by `on_navigation`; new windows opened by a page are denied by `on_new_window`.
- Endpoints are parsed and normalised before they are stored: `javascript:`, `data:`, `file:`, `vbscript:`, `about:`, `blob:`, `ms-settings:`, `ms-appx:` and `shell:` are rejected, userinfo is rejected, and only a `token` query parameter is accepted (then stripped from the stored URL).
- Tokens live in memory only, are redacted (`token=***`) from process logs, and never appear in the state file, the diagnostics text or the exposed endpoint strings.
- Remote endpoints require `https://` unless they are loopback.

See [docs/SECURITY.md](docs/SECURITY.md) for the threat model and the verifications behind these claims.

## Develop

```bash
npm install
npm run tauri dev      # Vite dev server on 127.0.0.1:1420 + the app
npm run typecheck      # tsc --noEmit
npm test               # vitest
cd src-tauri && cargo test      # 43 Rust tests
cd src-tauri && cargo clippy --all-targets
cd src-tauri && cargo build --release
npm run tauri build    # release build + NSIS installer
```

Rust tests cover endpoint validation, config serialisation and migration, profile discovery and naming, process ownership, readiness parsing, log redaction, health classification, pack manifests and the pack version range. Frontend tests cover shortcut routing and the switcher/validation helpers.

## Layout

```
src/                 React UI (views, components, lib/api.ts IPC surface)
src-tauri/src/       Rust backend
  model.rs           persisted schema (connections, windows, settings)
  endpoint.rs        URL parsing, scheme policy, origin checks
  store.rs           atomic state file, backups, legacy import
  profiles.rs        DSH discovery, profile listing/creation, CLI verification
  supervisor.rs      process spawn, readiness, redaction, owned-only termination
  probe.rs           health probing and local instance discovery
  packs.rs           plugin pack manifest, install/remove through the DSH CLI
  commands.rs        the IPC commands and window construction/restore
  lib.rs             tray, global hotkey, CLI flags, window events, restore
packs/navig-default/ versioned plugin pack manifest
docs/                audit/audit-report.md, ARCHITECTURE, SECURITY, USER-GUIDE, PACKS, VERIFICATION
```

## Limitations

- Windows only. The macOS/Linux paths exist in the Tauri API but are untested and excluded from the release matrix.
- The managed launch depends on DSH's documented `dsh web:` readiness line; a future DSH that changes that line breaks the parse (the app reports `timeout` instead of guessing).
- Attaching to an already-running instance requires that instance's login URL or an existing cookie in that connection's jar. DSH has no way to mint a token after launch, so a *fresh* jar cannot authenticate by itself — this is upstream design, not a bug.
- `dsh plugin` output is captured to `$DSH_HOME/logs/navig-harness-plugin-<time>.log`; the Pack view shows the tail, not a live stream.
- Connection export/import is not implemented (the plugin-pack manifest download is).
- A transitive `cargo-deny` licence scan is not wired into CI yet; direct dependency licences were audited by hand — see `THIRD-PARTY.md`.

## Licence

MIT — see [LICENSE](LICENSE). DSH itself is MIT (`Copyright (c) 2026 DeepSeek`). Tauri and its plugins are `Apache-2.0 OR MIT`. This project is an independent tool and does not present itself as a DeepSeek release.
