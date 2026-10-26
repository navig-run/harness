# Verification record

Everything below was executed on 2026-10-26 on Windows 11 (x64), against the locally installed DeepSeek Harness `0.2.0-rc.2`. Numbers are copied from the actual command output.

## Automated checks

| Check | Command | Result |
|---|---|---|
| TypeScript | `npx tsc --noEmit` | clean |
| Frontend tests | `npx vitest run` | **18 passed** (2 files: `hotkeys.test.ts`, `ui.test.ts`) |
| Frontend build | `npm run build` | `dist/assets/index-*.css` 12.95 kB, `index-*.js` 275.80 kB (83.74 kB gzip) |
| Rust formatting | `cargo fmt --all -- --check` | clean |
| Rust lint | `cargo clippy --all-targets -- -D warnings` | clean — CI runs exactly this, and it was failing before the last pass (`i64` casts, two derivable `Default` impls, three literal-bool asserts) |
| Rust build | `cargo check --all-targets` | clean, zero warnings |
| Rust tests | `cargo test` | **43 passed**, 0 failed |
| Release build | `npm run tauri build` | release profile in 2m 15s; NSIS installer 2.18 MiB |

## Real end-to-end run (debug binary, `--open web`)

1. Seeded `%APPDATA%\run.navig.harness\state.json` with one Local Managed connection (`web` profile, id `11111111-1111-4111-8111-111111111111`).
2. `navig-harness.exe --open web` — the log line `navig-harness: Imported the last target of the retired DSH Switch app.` proved the legacy migration path ran once, on a real `%LOCALAPPDATA%\dsh-switch\config.json`.
3. Spawned child verified with `Get-CimInstance Win32_Process`:
   `"C:\Program Files\nvm4w\nodejs\node.exe" "…\@deepseek-ai\dsh\lib\bin.js" --profile web --no-open --port 18400 --host 127.0.0.1`
   and `Get-NetTCPConnection` showed `127.0.0.1:18400` LISTENING under that PID.
4. Window enumeration showed two top-level windows for the app process: `NAVIG Harness` and `web — NAVIG Harness`.
5. `%APPDATA%\run.navig.harness\sessions\11111111-1111-4111-8111-111111111111\EBWebView` existed for exactly that connection — the per-connection WebView2 data directory is real, not just configured.
6. The DSH window came up **fully authenticated** ("Into the Unknown" home, workspace list) — i.e. readiness parse → one-time token → cookie exchange → authenticated UI all worked in one pass. That capture was a whole-desktop grab containing unrelated windows, so it is not committed; the same authenticated window from the restore run is `artifacts/verification/dsh-window-restored.png`.
7. Cleanup: `Stop-Process` for the app, `taskkill /PID 28644 /T /F` for the managed tree; no `navig-harness` or `dsh` node process remained.

### What that run also exposed

The **debug** binary loads `build.devUrl` (`http://localhost:1420`) when it is built without the Vite dev server, so the manager window showed "localhost refused to connect". That is expected Tauri behaviour for an unbundled dev asset, and it is why the UI is verified from the release build below. It is recorded here because "the manager window was blank" is exactly the kind of finding that must not be quietly omitted.

## Release build verification

- `npm run tauri build` produced `src-tauri/target/release/navig-harness.exe` and `src-tauri/target/release/bundle/nsis/NAVIG Harness_0.1.0_x64-setup.exe` (2.17 MiB).
- Launching the release binary from Explorer loaded the embedded frontend: the manager rendered the rail, the connection list with both the seeded managed connection and the imported DSH Switch connection, the detail pane (health, type, ownership, close behaviour, window behaviour, tags, id), the process-log panel, and the status bar (`dsh 0.2.0-rc.2 · Local managed · … · 1 window`, `v0.1.0`).
- That run surfaced two honesty defects, both fixed before the final build:
  1. a persisted `connected` badge survived a restart even though the process was gone — `commands::reconcile` now marks an owned connection `stopped` ("Not running. Nothing started by this app is serving this connection…") and resets a non-owned `connected` to `unknown` ("Not verified since NAVIG Harness started. Press Test to check it.").
  2. a stale window record inflated the window count for a window that no longer existed — `reconcile` now prunes window records whose label is not among the live windows.
- The same run showed the detail pane stretching across an ultra-wide window, so `.detail > *` is capped at 940 px.

## Restore, single instance and the final build

Final scenario (`state.json` with connection `web`, `autoConnect: true`, `preferredPort: 18400`, one `dsh-<uuid>` window record; nothing running):

| Step | Observed |
|---|---|
| Launch once | one `navig-harness.exe`; it spawned `node …bin.js --profile web --no-open --port 18401 --host 127.0.0.1` as its own child (18400 was still held by an orphan from an earlier force-kill, so the supervisor took the next free port and reported **18401** everywhere) |
| Persisted health | `web` → `connected`, "Started and owned by NAVIG Harness."; the imported DSH Switch connection → `offline`, "Nothing is listening at 127.0.0.1:64806 (connection timed out). Start the instance, then test again." |
| Window record | one record kept, and the restored window (`web — NAVIG Harness`) came up **already authenticated** — the cookie in `%APPDATA%\run.navig.harness\sessions\<connection-id>\EBWebView` survived the app restart |
| Manager after restore | `running` pill, `connected`, port 18401, "Last connected 1 min ago", status bar `1 supervised · 1 window`; process log shows the real launch line and `token=***` — redaction visible in a shipped screenshot |
| Second launch `--open web` | exited in under 15 s with code 0, exactly one app process remained (single-instance handoff) |

Defect found by this run and fixed: the manager painted `stopped` / `0 supervised` because it rendered before the restore thread launched anything. Restore now calls `commands::mark_live` for what it started, prunes only afterwards, and emits `state-changed`; the frontend listens for it and re-reads the report. Evidence: `artifacts/verification/manager-restored.png` and `artifacts/verification/dsh-window-restored.png`.

Known consequence, by design: force-killing the manager (Task Manager) leaves an owned server running, because `stopOwnedOnExit` defaults to off. It keeps serving, is no longer supervised, and can be re-attached from "Listening on this machine" on the Profiles view.

## Manual verification still outstanding (honest list)

These were **not** executed, and are recorded as gaps rather than assumed:

- Attaching to an independently running remote DSH instance over HTTPS (no remote was provisioned for this build).
- A real TLS failure against a bad certificate (classification is unit-tested by string match only).
- Installing the plugin pack into a disposable profile end to end (the manifest parses and the CLI wrapper is unit-tested; the install path was not run against npm in this session because it mutates a real profile's dependency tree).
- Restoring windows after a full restart with more than one connection open.
- Cross-instance cookie-replay attempts (isolation is structural and observed on disk, not attacked).
