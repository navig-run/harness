# Architecture

NAVIG Harness is a thin, opinionated shell around DeepSeek Harness. It owns *where instances live and how they are reached*; DSH owns everything behind HTTP.

```
┌──────────────────────────────────────────────────────────────────────┐
│ React UI (src/)                                                      │
│  ConnectionsView  ProfilesView  WindowsView  PacksView  SettingsView │
│  Switcher (Ctrl+K)   ConnectionForm   Toasts                         │
│  lib/api.ts = the only place that calls invoke()                     │
└───────────────────────────────┬──────────────────────────────────────┘
                                │ typed commands (31), camelCase args
┌───────────────────────────────▼──────────────────────────────────────┐
│ Rust backend (src-tauri/src/)                                        │
│  commands.rs   IPC surface, validation, window construction          │
│  model.rs      persisted schema (connections, windows, settings)     │
│  store.rs      atomic JSON + .bak + quarantine + legacy import       │
│  endpoint.rs   URL policy: schemes, userinfo, token extraction,      │
│                authority(), same_origin(), with_token()              │
│  profiles.rs   $DSH_HOME discovery, bundle inspection, managed       │
│                profile creation, CLI location and verification       │
│  supervisor.rs spawn, readiness line, log ring (redacted),           │
│                owned-only termination                                │
│  probe.rs      health classification + local instance discovery      │
│  packs.rs      compiled-in pack manifest, install/remove via the     │
│                upstream `dsh plugin` CLI                              │
│  lib.rs        tray, global hotkey, CLI flags, window events,        │
│                geometry persistence, restore                          │
└───────────┬──────────────────────────────────┬───────────────────────┘
            │ spawn (typed argv, no shell)     │ WebView2 (per connection
            ▼                                  ▼  data directory)
   node …/@deepseek-ai/dsh/lib/bin.js      dsh web UI in a native window
   --profile <p> --no-open --port <n>
   --host 127.0.0.1
```

## Ownership boundary

| Thing | Owner |
|---|---|
| AI execution, sessions, agents, tools, models, plugins | DSH |
| Browser-session cookie and its signing secret | DSH (`$DSH_HOME/.credentials.yaml`) |
| Process lifetime of a *managed* instance | NAVIG Harness (`supervisor`) |
| Process lifetime of anything else | whoever started it |
| Connection registry, window records, settings | NAVIG Harness (`state.json`) |
| Pack contents and install result | the DSH CLI; this app orchestrates and verifies |

`Supervisor::stop()` returns `false` for a connection it did not launch, and `Connection::may_stop_process()` is true only for `localManaged`. There is no code path that kills an arbitrary PID.

## Launch sequence (Local Managed)

1. `profiles::locate()` finds the DSH CLI (`NAVIG_HARNESS_DSH_BIN`, Node's directory, `%APPDATA%\npm`, `%ProgramFiles%\nodejs`, `C:\Program Files\nvm4w\nodejs`) and confirms it with `node <bin> --version`.
2. `Supervisor::launch` spawns `node <bin> --profile <p> --no-open --port <n> --host 127.0.0.1` with `CREATE_NO_WINDOW`, piped stdout/stderr, and `DSH_HOME` from the environment.
3. Port: the connection's `preferredPort` when free (and `stablePorts` is on), else the first free port in `18400..=18499`, else `0` so DSH picks one.
4. Readiness: stdout lines are matched against `^dsh web: (\S+)`; the URL must carry a `token` parameter. Every other line goes into a 400-entry ring buffer with `token=…` replaced by `token=***`.
5. The token is moved into `AppRuntime::pending_tokens` (memory only). `resolve_url` hands the browser `<base>/?token=…` exactly once; `open_window_for` forgets it right after the window is built, so no later navigation can replay it.
6. DSH answers `303` and sets `dsh-auth-<hash>` in *that connection's* WebView2 jar. The window proceeds to the authenticated UI.

## Window model

- Window identity is independent of connection and profile identity: `WindowRecord { id, label: "dsh-<uuid>", connection_id, … }`.
- `WebviewWindowBuilder` is created with `data_directory(<appdata>/sessions/<connection-id>)`, `on_navigation` limited to the connection's origin, and `on_new_window` denied.
- Two behaviours per connection: `focusExisting` (default) focuses the connection's most recent window; "Open new window" forces a second one.
- Geometry is saved as logical points (physical ÷ `scale_factor`) when a window closes and restored as a preset on start-up, only if `restoreWindows` is on.
- Closing a DSH window never stops the process; with `keepRunning` (default) the instance stays supervised and reachable from the Windows list.

## Start-up order

The manager window paints before any restore work happens, so three things are deliberately sequenced rather than raced:

1. `AppRuntime::new` loads `state.json` and imports the retired DSH Switch target once.
2. `bootstrap` (first IPC) calls `commands::reconcile`, which downgrades health claims a restart invalidated — an owned connection that is not in the supervisor becomes `stopped`, a remote `connected` becomes `unknown` — and does **not** touch window records.
3. A background restore thread launches auto-connect connections, reopens their windows, calls `commands::mark_live` for what it started, prunes records it could not reopen (`commands::prune_windows`), then emits `state-changed`; the manager re-reads the report on that event.

One instance owns the registry: `tauri-plugin-single-instance` focuses the running manager and forwards a second launch's `--open` argument instead of starting a rival process, which would otherwise race on `state.json` and on the global hotkey.

A second instance is also why the hotkey failure is logged rather than fatal: `navig-harness: could not register the global hotkey <keys>: HotKey already registered` means another application owns that combination, and the manager still runs.

## Session isolation

WebView2 jars are per *data directory*, not per window. Loopback DSH instances all live on `127.0.0.1`, and although DSH's cookie *name* and HMAC audience include the port, the cookie *value* is readable by any page on the host that the jar serves. So isolation is a hard requirement, not a nicety:

- One data directory per connection: `%APPDATA%\run.navig.harness\sessions\<connection-id>`.
- Windows of the same connection share it deliberately (same authenticated instance).
- Two connections never share a jar. Verified on disk during the end-to-end run.

## Persistence

`state.json` (`%APPDATA%\run.navig.harness`) holds connections, window records, settings and the legacy-import note. Writes go to `state.json.tmp`, are `sync_all`-ed, the previous file is copied to `state.json.bak`, then the temp file is renamed over the primary. On load: missing primary → try `.bak`; unreadable JSON → quarantine as `state.corrupt-<ms>.json` and fall back; `schemaVersion` newer than 1 → quarantine as `state.future-<ms>.json` and refuse rather than downgrade.

The retired DSH Switch `config.json` is imported exactly once (its `lastUrl` becomes a connection, the original file is copied to `<data>/backups/`), and the import is recorded in `state.legacy`.

## Failure surfaces

| Situation | Behaviour |
|---|---|
| DSH CLI missing | `bootstrap.dsh = null`, `dshError` explains how to point `NAVIG_HARNESS_DSH_BIN` at it |
| Profile deleted after being saved | launch fails with `DshCliMissing`/`profile` error; the row stays, the health shows `stopped`/`offline` |
| Remote offline / DNS failure | `HealthState::offline` with the underlying message |
| Closed loopback port | fast 300 ms TCP check → `offline` ("Nothing is listening at 127.0.0.1:PORT"), not a 4-second timeout |
| TLS problem | `tlsError`; the app never disables verification |
| 401 from DSH | `authRequired` — the message says to attach the login URL |
| 403 from the trust fence | `blocked` |
| Non-DSH 200 | `incompatible` (an HTML page without `__dsh_boot__` is not proof of a DSH) |
| Crash mid-write | `.bak` restores the previous state |
| Stale window record | pruned when the window is gone; restore skips what it cannot reopen |
| Token expired | the next navigation shows DSH's own 401; the app reports `authRequired` on Test |

## Why no remote daemon

Remote Direct/Tunnel only open a URL. Anything more would need an authenticated privileged agent on the remote host — explicitly out of scope for this release, and a much larger security surface than a desktop viewer justifies.
