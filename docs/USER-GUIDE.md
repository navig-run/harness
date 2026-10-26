# User guide — connections and profiles

## The four connection kinds

| Kind | What it means | What the app does |
|---|---|---|
| **Local Managed** | A DSH profile this app starts and supervises | Spawns the profile on a free port (preferring `preferredPort`), waits for readiness, opens a window, tracks the process tree |
| **Local Existing** | A DSH already listening on this machine | Only opens a window at that loopback URL. Nothing is started or stopped |
| **Remote Direct** | An `https://` endpoint you can reach directly | Opens a window. `http://` is accepted only for loopback |
| **Remote Tunnel** | The same, but the URL is a tunnel/VPN/proxy endpoint | Identical handling; the type exists so the registry tells the truth about how the instance is reached |

Endpoints are normalised on save: bare `host:port` becomes a URL, loopback defaults to `http`, everything else requires `https`, the trailing slash is added, and a `?token=…` you paste is extracted, used once, and stripped from what is stored.

### Adding one

**Connections → Add connection.**

- Local Managed: pick a web-capable profile from the list. `headless`, `acp`, `sdk` profiles are hidden because they serve no browser UI; the Electron-managed `desktop` profile is refused by DSH itself.
- Local Existing / Remote: paste the URL. If you have a fresh instance's console open, paste the whole authenticated URL including `?token=` — that is the only way to authenticate a jar that has no cookie yet.
- **Test** classifies the result: `connected`, `auth required`, `incompatible` (answered, but not a DSH), `blocked` (its trust fence refused us), `TLS error`, `offline`, `timeout`. A plain HTTP 200 is reported as `incompatible`, never as "connected".
- "Listening on this machine" is a manual scan (six common ports plus 18400–18499) — press it, don't expect background polling.

### Window behaviour

- `focusExisting` (default): pressing Connect on a connection that already has windows focuses the most recent one.
- "New window" always creates another window, even for the same connection.
- `closeProcess` is only offered for Local Managed: `Keep running` (default) leaves the server alive when its window closes, `Stop process` ends the tree this app started.

## Profiles

**Profiles** reads `$DSH_HOME/profiles/*` and shows, per profile: web-capable or not, bundle count, whether NAVIG Harness manages it, whether it is the Electron-managed `desktop` profile, and whether it is currently running.

- **Start** launches it as a Local Managed connection. The first time, a connection for that profile is created (named after the profile) and then reused, so you do not accumulate duplicates.
- **Create managed profile** writes a new directory named `navig-harness-<slug>` containing the documented three files: `package.json` with bundles `["@deepseek-ai/dsh-base","@deepseek-ai/dsh-web-app"]`, a `cordis.patch.yml` starting as `[]`, and `pnpm-workspace.yaml`. If the directory already exists the operation is refused — nothing is ever overwritten. The profile is then verified with `dsh --profile <n> --dump-default-config` and rejected if that dump does not mention `@deepseek-ai/dsh-web-app`.
- **Open folder** reveals the profile directory in Explorer.

Why the app writes the package.json itself: `dsh plugin --profile <new-name>` initialises unknown names with only `@deepseek-ai/dsh-base`, which is *not* web-capable. Writing the web bundle list is the only way to get a web profile with a chosen name without inventing a CLI template.

## Windows view

Two tables:

1. **Open windows** — label, connection, size, age, with Focus / Reload / Close. Closing a window only closes that window; the process keeps running.
2. **Supervised processes** — only instances this app spawned: PID, port, start time, copyable plain URL, last log lines, Stop. Stopping ends the tree the app created and nothing else. Attached and remote instances never appear here.

## Settings

| Setting | Effect |
|---|---|
| Restore windows on start | Reopens the previous session's windows (Local Managed ones only when they were auto-connected) |
| Prefer the connection's port | Uses `preferredPort` when it is free, else the 18400–18499 range |
| Keep running in the tray | Closing the manager hides it; Quit exits |
| Stop supervised processes on exit | Off by default: quitting the manager leaves managed servers running unless you enable this |
| Launch timeout | How long to wait for the readiness line (5–180 s, default 60 s) |
| Probe timeout | Per-request health timeout (500–15000 ms, default 4000) |
| Global hotkey | Default `Ctrl+Alt+Space`; clear the field to disable |
| Default connection | What tray → "Default window" and `--open` without a name use |

**Diagnostics** shows the app version, data directory, `$DSH_HOME`, profiles root, the located DSH binary (or the error), and the supervised PIDs. "Copy diagnostics" deliberately contains no tokens.

## Command line

```
navig-harness.exe                 # open the manager
navig-harness.exe --open <name>   # start/prepare that connection and open its window
navig-harness.exe --open=<id>     # same, by connection id
```

`--open` matches only against the connection registry; it is not a launcher for arbitrary commands.

## Recovery behaviour

- A corrupt `state.json` is quarantined (`state.corrupt-<ms>.json`) and the `.bak` copy is used.
- A `state.json` written by a newer version is quarantined (`state.future-<ms>.json`) and the app refuses to downgrade rather than silently dropping fields.
- The retired **DSH Switch** config at `%LOCALAPPDATA%\dsh-switch\config.json` is imported once (its last target becomes a connection, the original file is copied into `backups/`).
- A restored window whose connection no longer launches is skipped and its record is pruned; the reason appears in the status bar/toast rather than as a crash.
