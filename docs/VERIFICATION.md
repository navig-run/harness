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

## Two local profiles at once, window independence and the Quick Switcher

Scenario: two `localManaged` connections seeded in `state.json` — `web` (`preferredPort: 18400`) and `navig` (`preferredPort: 18410`) — both `autoConnect: true`, one window record each; nothing running.

| Step | Observed |
|---|---|
| Launch | the app spawned **two** children of its own PID: `--profile web --no-open --port 18400` (pid 65240) and `--profile navig --no-open --port 18410` (pid 38528); both listeners confirmed with `Get-NetTCPConnection` |
| Windows | `web — NAVIG Harness` and `navig — NAVIG Harness` as separate native windows for the same app |
| Sessions | the `navig` window opened on DSH's first-run "Preview Notice" while `web` showed its own home screen — the two connections really do hold different sessions, not one shared cookie jar. Three jars existed on disk: `sessions/11111111-…` (web), `sessions/22222222-…` (navig), `sessions/73bb1c5b-…` (the imported connection) |
| Close one window | `WM_CLOSE` on the `navig` window left **both** node processes running (`keepRunning`), left the `web` window untouched, and pruned exactly one window record (2 → 1, the remaining one titled `web`) |
| Quick Switcher | after focus, a real `Ctrl+K` keystroke (`keybd_event`) opened the palette: 3 connections with their live state (`Connected`, `Offline`, `Stopped`), the one open window, and the discovered profiles annotated web-capable or not |

Defect found by that last step and fixed: the palette rows ran title and subtitle together, and the `esc` chip sat inside the text field, because `.switcher__input` was styled as if it were the `<input>` itself and `.switcher__text` was inline. `.switcher__input` is now a flex row around the icon, field and chip, and `.switcher__text` stacks title over subtitle. Evidence: `artifacts/verification/quick-switcher.png`, `artifacts/verification/window-web-profile.png`, `artifacts/verification/window-navig-profile.png`.

## Manual verification still outstanding (honest list)

These were **not** executed, and are recorded as gaps rather than assumed:

- Attaching to an independently running remote DSH instance over HTTPS (no remote was provisioned for this build; classification is unit-tested and the TLS path is proven against a real certificate, but no live remote DSH was ever attached).
- Cross-instance cookie-replay attempts (isolation is structural and observed on disk, not attacked).
- Clicking "Install" for a pack entry inside the Packs view. The install path itself is proven end to end against npm (`packs::tests::pack_install_round_trips_against_npm`), and the view renders the same command's DTOs, but the button was not pressed in a running window.

Gaps that used to be on this list and are now closed, each with evidence further down this page: a real TLS failure, a real plugin install from npm, restoring multiple windows after a restart, and installing/launching/uninstalling the packaged installer.

## Re-verification after a 33-day gap (2026-11-28)

The tree was untouched between 2026-10-26 and 2026-11-28 (three commits, clean working tree, no remotes). Everything below was re-run on the same machine on 2026-11-28, against the same installed DeepSeek Harness `0.2.0-rc.2` — the runtime did not move, so the pack's `dshRange` (`>=0.2.0-rc.2, <0.3.0-0`) still describes the machine truthfully. Toolchain: Node `v24.11.1`, npm `11.6.2`, rustc/cargo `1.94.0`.

| Check | Result |
|---|---|
| `npm run typecheck` | clean |
| `npx vitest run` | **18 passed** (2 files) |
| `npm run build` | `index-*.css` 13.23 kB, `index-*.js` 277.68 kB (84.49 kB gzip) |
| `cargo fmt --check` | clean |
| `cargo clippy --all-targets -- -D warnings` | clean |
| `cargo test` | **43 passed**, 0 failed |
| `npm run tauri build` | release profile **2m 55s**; `NAVIG Harness_0.1.0_x64-setup.exe` **2,285,747 bytes** (2.18 MiB) |

Launch smoke test of that fresh build: one `navig-harness.exe` (pid 19896) and one child `node …bin.js --profile web --no-open --port 18400 --host 127.0.0.1` (pid 37424) listening on `127.0.0.1:18400`; windows `NAVIG Harness` and `web — NAVIG Harness`; the manager reported `running`, `connected`, "Started and owned by NAVIG Harness.", the launch line and `token=***` in the redacted log. Evidence: `artifacts/verification/reverify-manager.png`, `artifacts/verification/reverify-dsh.png`.

The Settings view was captured on the final build as well (`artifacts/verification/settings-view.png`): lifecycle toggles, the two timing fields with their bounds, the global hotkey, the default-connection select, and the Diagnostics block reading real values from the running app (`NAVIG Harness 0.1.0`, data directory `C:\Users\subdose\AppData\Roaming\run.navig.harness`, DSH home `C:\Users\subdose\.dsh`, profiles path, DSH runtime `0.2.0-rc.2` with its `…\dsh\lib\bin.js` path, and the supervised connection id) plus "No startup warnings were recorded."

Two findings from the re-run:

1. **`autoConnect` only acts when a window is being restored.** `lib.rs` restores recorded windows and, for a `LocalManaged` record whose connection has `autoConnect`, launches the profile; a connection with no recorded window is not started at app open. The form label said "Start this connection when the app opens", which overstated it, and is now "Start this profile when its window is restored" — matching `docs/USER-GUIDE.md`.
2. **Dependency drift is maintenance, not breakage.** `npm outdated` reports newer in-range versions (`@tauri-apps/api` 2.13.0, `@tauri-apps/cli` 2.12.6, `@types/react` 19.3.3, `vite` 7.3.8) and newer majors (`vite` 8, `vitest` 5, `@vitejs/plugin-react` 6, `typescript` 7). Nothing was upgraded: every gate above is green on the pinned tree, and a month-old app should not take four major bumps without a reason. This is recorded so the next maintainer knows the drift is measured, not overlooked.

The branch was also renamed `master` → `main`, because `.github/workflows/ci.yml` triggers on `main` and would otherwise never have run.

## Closing two gaps with real counterparts (2026-11-28)

### A real untrusted certificate is classified as `tlsError`

Test: `probe::tests::a_self_signed_certificate_is_reported_as_a_tls_error`. It starts `src-tauri/tests/fixtures/https_selfsigned.mjs` — a Node HTTPS server holding `src-tauri/tests/fixtures/selfsigned.pfx`, a throwaway certificate created with `New-SelfSignedCertificate` and deleted from the store afterwards. The server answers `200` with a body that would classify as `connected`, so only the certificate can make the probe fail.

Result: `probe()` returns `HealthState::TlsError` against `https://127.0.0.1:<port>/`. Where `node` is not on `PATH` the test prints that it skipped instead of passing silently. This is no longer a string-matching unit test on an error message: the app really does refuse a certificate it cannot verify, and says so.

### A real plugin install from npm round-trips

Test: `packs::tests::pack_install_round_trips_against_npm`, `#[ignore]`d because it needs network and pnpm (`cargo test -- --ignored pack_install_round_trips_against_npm`). It builds a **throwaway `DSH_HOME`** in `%TEMP%`, writes a managed profile exactly as `profiles::create` does, and then calls the real `install()` and `remove()`.

**It found a blocking defect on the first run.** `install()` called `dsh plugin --profile <p> add <name>@<version>`, and pnpm refused every time with:

```
ERR_PNPM_ADDING_TO_ROOT  Running this command will add the dependency to the workspace root,
which might not be what you want … run this command again with the -w flag
```

Every DSH profile carries a `pnpm-workspace.yaml` (`packages: ['.']`), so the profile *is* a pnpm workspace root and a root dependency change needs `-w`. The same failure reproduces with the upstream CLI alone (`dsh plugin --profile trial add dsh-notify-me@1.14.2` in a fresh `DSH_HOME`), so it is a property of the upstream tool contract, not of this wrapper. Fixed by passing `-w` for both `add` and `remove`; with the flag the install succeeds (`+ dsh-notify-me 1.14.2`), DSH appends the plugin to the profile bundles itself, and `remove` takes it back out of `package.json`.

Measured: install 0.98 s, the test round trip 3.76 s, `package.json` inspected before and after each direction. The `#[ignore]` keeps `cargo test` offline and fast; the test is the record that this path works, and it is the reason a broken pack install cannot ship again.



## Final installer for the committed tree (2026-11-28)

After the pack-install fix and the TLS test landed (`6815d5a`), the release build was re-run so the shipped artifact matches the committed source:

| Item | Value |
|---|---|
| Command | `npm run tauri build` |
| Release profile | **2m 50s** |
| Frontend | `dist/assets/index-3xo3DCah.js` 277.69 kB (84.49 kB gzip) |
| Installer | `src-tauri/target/release/bundle/nsis/NAVIG Harness_0.1.0_x64-setup.exe` |
| Size | **2,283,865 bytes** (2.18 MiB) |
| SHA-256 | `1a89e5096c3d8d9e9a5abf28679cd47c6ba803e01ae4cb388c19fb19bc001696` |

The earlier hash (`51F6DFD0…`) belongs to the pre-fix build and is superseded: a binary that cannot install a plugin from its own pack is not the artifact to publish.

## The installer was actually installed (2026-11-28)

Building an installer is not the same as having one that installs. Measured round trip of the artifact above on this machine:

| Step | Observed |
|---|---|
| `"NAVIG Harness_0.1.0_x64-setup.exe" /S` | exit code **0**, no prompt |
| Installed files | `%LOCALAPPDATA%\NAVIG Harness\navig-harness.exe` (6,073,344 bytes) + `uninstall.exe` |
| Start menu | `…\Start Menu\Programs\NAVIG Harness.lnk` |
| Add/Remove Programs | `NAVIG Harness` **0.1.0** with `UninstallString` → `%LOCALAPPDATA%\NAVIG Harness\uninstall.exe` |
| Launch from the installed path | app started (pid 32552), spawned its own DSH child, windows `NAVIG Harness` and `web — NAVIG Harness` |
| `uninstall.exe /S` | exit 0; the install directory is gone and the `NAVIG Harness` uninstall entry no longer resolves |

`installMode` is `currentUser`, so nothing was written to a system location and no elevation was involved. The app's data directory (`%APPDATA%\run.navig.harness`) is intentionally left in place by the uninstaller; that is where connections and sessions live, and removing a program must not delete a user's registry of DSH instances.

One cosmetic observation from the window enumeration: a helper window titled `run.navig.harness-siw` is created by the single-instance plugin. It is not shown to the user in normal use (the manager and DSH windows are the visible pair), and it is listed here rather than hidden because "there is an extra hidden window" is a fact about the app, not a defect to omit.

## Two windows restored after a restart (2026-11-28)

The earlier restore run had one recorded window, which left "does multi-window restore actually work" as a gap. It was closed by staging exactly that state: two `LocalManaged` connections (`web` preferred port 18400, `navig` preferred 18410, both `autoConnect`), two window records at known geometry — `web` 60,60 1180×800 and `navig` 420,120 1040×720 — with every health value reset to `unknown` and `lastConnectedAt` cleared, then starting the app once and waiting 45 s.

| Thing | Observed |
|---|---|
| Processes | app pid 20116 with **two** children: `--profile web --port 18400` (pid 54100) and `--profile navig --port 18410` (pid 5552) |
| Windows | `web — NAVIG Harness` at 75,75 **1493×1047** and `navig — NAVIG Harness` at 525,150 **1318×947** |
| Geometry | both match the records in logical units × the 125 % DPI scale (1180×1.25≈1493, 1040×1.25≈1318, 420×1.25≈525), i.e. the app restores the size the user had, not a default |
| Authentication | both windows came up **already signed in**, with no new token minted — the per-connection cookie jars survived the restart |
| Persisted state after restore | 2 window records kept; `web` → `connected` port 18400; `navig` → `connected` port 18410; the imported DSH Switch connection stayed `unknown` |

Evidence: `artifacts/verification/restore-two-windows-web.png` and `artifacts/verification/restore-two-windows-navig.png`. Note the red "Failed to load history … written by a newer harness" text inside the `navig` window: that is DSH refusing to open a session log created by a newer DSH build, which is the upstream engine's own message and has nothing to do with this app.

Both children were stopped afterwards with their tree (`taskkill /PID … /T /F`) and the machine left with no `navig-harness` and no DSH node processes running.

## Profiles view: unstartable rows now say why (2026-11-28)

An operator testing the published build reported that every profile row offered a **Start** button, so a
profile with no web surface (`acp`, `dsh-tui`, `headless`, `sdk`) and the Electron-managed `desktop` profile
looked startable. The backend already refused them; the view did not say so. Measured with a verification
build (own app identifier, so it could run beside the operator's instance) captured in
`artifacts/verification/profiles-view-fixed.png`:

- Disabled Start buttons drop to 30 % opacity with the muted border and label, so they no longer read as a
  dimmed live action, and each carries its reason on a wrapping span — a disabled `<button>` swallows
  pointer events, so a tooltip on the button itself would never show.
- A profile that is already running offers **Open window** instead of Start; the connections detail button
  reads **Open window** for a running connection, because it focuses the existing window.
- The panel states which CLI is used and why a newer DSH Desktop writes session logs this version refuses
  ("written by a newer harness"), with `NAVIG_HARNESS_DSH_BIN` / a separate `DSH_HOME` as the remedy.
- The empty Packs view links straight to Profiles instead of only naming it.
- Section titles were flex-aligned after the same capture showed `PROFILES11 DISCOVERED` glued together.
