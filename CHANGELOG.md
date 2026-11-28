# Changelog

All notable changes to NAVIG Harness are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses semantic versioning.

## [Unreleased]

### Fixed

- **Plugin pack installs never worked.** `install()`/`remove()` ran `dsh plugin --profile <p> add <name>@<version>`, and pnpm rejected every run with `ERR_PNPM_ADDING_TO_ROOT`, because a DSH profile is a pnpm workspace root (`pnpm-workspace.yaml` → `packages: ['.']`). Both directions now pass `-w`; a real install into a throwaway `DSH_HOME` verifies the dependency lands in `package.json` and `remove` takes it back out.

### Changed

- Renamed the default branch `master` → `main`, so `.github/workflows/ci.yml` (which triggers on `main`) actually runs.
- The "auto connect" checkbox now reads "Start this profile when its window is restored". It previously said "when the app opens", which overstated the behaviour: `lib.rs` only launches an owned profile while restoring a recorded window.

### Verified

- Full gate re-run on 2026-11-28 after a 33-day gap, on an unchanged tree and the same installed DSH `0.2.0-rc.2`: `tsc` clean, 18 frontend tests, 44 Rust tests (1 ignored, network-bound), `cargo fmt`/`clippy` clean, release build 2m 55s, installer 2,285,747 bytes, and a launch smoke test that spawned `--profile web --port 18400` and restored an authenticated window. Recorded in `docs/VERIFICATION.md`.
- Two former gaps are now covered by real counterparts instead of inspection: an unpinned certificate served from a real HTTPS fixture is classified `tlsError`, and a real npm plugin install round trip runs against a disposable `DSH_HOME`.
- Dependency drift measured with `npm outdated` and deliberately not applied (in-range patch bumps plus four major versions available).

## [0.1.0] — 2026-10-26

First functional release. Windows x64, Tauri v2, DSH `0.2.0-rc.2` verified.

### Added

- **Connection registry** with four kinds (Local Managed, Local Existing, Remote Direct, Remote Tunnel), stable UUIDs, favourites, tags, per-connection window and close behaviour, and atomic persisted state.
- **Managed launch** of DSH web profiles: typed argv, `CREATE_NO_WINDOW`, `--host 127.0.0.1`, preferred-port or 18400–18499 allocation, readiness parsed from the documented `dsh web:` line, one-time token exchange into the connection's own WebView2 jar, and a redacted log ring.
- **Ownership-safe supervision**: only trees this app spawned can be stopped; `stop_managed` returns `false` otherwise, and an exit hook stops owned processes only when the setting is enabled.
- **Native multi-window manager**: several windows per connection, per-connection `data_directory` isolation, `on_navigation` origin checks, `on_new_window` denial, geometry persistence and restart restore.
- **Local profile manager**: discovery of `$DSH_HOME/profiles/*`, web-capable detection, reserved-profile protection, managed profile creation (`navig-harness-<slug>`) verified with `--dump-default-config`, and reveal-in-Explorer.
- **Quick Switcher** (`Ctrl+K`) with fuzzy matching over connections, profiles and open windows; window-scoped shortcuts for new window (`Ctrl+Shift+N`), favourites (`Ctrl+1..9`), hide (`Ctrl+W`) and reload (`Ctrl+R`); optional global show-manager hotkey.
- **Health classification** distinguishing `connected`, `authRequired`, `incompatible`, `blocked`, `tlsError`, `offline` and `timeout`, with a fast loopback TCP check so a closed port reads as offline instead of slow.
- **Plugin pack support**: compiled-in manifest, `>=0.2.0-rc.2, <0.3.0-0` range check against the installed DSH, install/remove through `dsh plugin --profile …`, post-install verification against `package.json`, bounded runtime and log tail, and manifest export.
- **Settings and diagnostics**: restore/tray/exit behaviour, port preference, timeouts, default connection, hotkey, and a token-free diagnostics panel.
- **Recovery**: atomic state writes with `.bak`, quarantine of corrupt or future-schema files, and a one-time import of the retired DSH Switch configuration.
- **Original identity**: graphite/charcoal interface with hairline separators, monospace telemetry and a generated bracket mark for the app icon.
- **Documentation**: audit report, architecture, security threat model and verification record, user guide, pack documentation, third-party notices.

### Verified on real runs

- `cargo test` — 43 passed.
- `npx vitest run` — 18 passed.
- `npx tsc --noEmit` — clean; `npm run build` — 275.80 kB JS (83.74 kB gzip) + 12.95 kB CSS.
- Managed launch of the `web` profile on `127.0.0.1:18400`, authenticated DSH window, per-connection cookie jar created on disk, legacy import executed, all test processes cleaned up.

### Known limitations

- Windows only; no macOS/Linux artefacts.
- A fresh WebView2 jar cannot authenticate to an already-running DSH without that instance's login URL — an upstream constraint, documented rather than worked around.
- Connection export/import is not implemented.
- Transitive licence scan (`cargo-deny`) is not part of CI.

### Verified beyond the build

- The NSIS installer was installed silently (`/S`), launched from its installed path (it started and opened its managed DSH window), and uninstalled silently (`uninstall.exe /S`). Install directory, Start-menu shortcut and Add/Remove entry all appeared and disappeared as expected. Recorded in `docs/VERIFICATION.md`.
