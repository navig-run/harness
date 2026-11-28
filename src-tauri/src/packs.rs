//! The optional NAVIG plugin pack.
//!
//! A pack is *data*, not code: `packs/navig-default/pack.json` is compiled into the binary with
//! `include_str!`, so there is no loose manifest to lose beside the executable and no download step
//! that could be tampered with. Installing an entry is delegated to the upstream CLI
//! (`node <bin> plugin --profile <p> add <name>@<version>`), which means pnpm, peer-dependency
//! checks, the profile lock file, and DSH's own diagnostics all behave exactly as they do on the
//! command line. This module never writes a profile file itself, so a failed install cannot leave a
//! half-edited `package.json` behind.
//!
//! Only profiles whose name starts with the managed prefix are writable from here.
//!
//! `dshRange` in the manifest uses Rust `semver` comparator syntax (comma-separated): `>=0.2.0-rc.2, <0.3.0-0`.
//! That has the same prerelease rule as npm, so a manifest written for a tested prerelease does not
//! silently claim compatibility with a later prerelease of the same minor line.

use crate::profiles;
use semver::{Version, VersionReq};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The manifest is part of the binary.
const MANIFEST: &str = include_str!("../../packs/navig-default/pack.json");

/// Installing a plugin runs pnpm, which can take a while on a cold cache.
const INSTALL_TIMEOUT: Duration = Duration::from_secs(240);
/// How much of the CLI log is quoted back on failure.
const LOG_TAIL_BYTES: u64 = 8 * 1024;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackEntry {
    pub name: String,
    pub version: String,
    /// Registry the entry is fetched from; currently always `npm`.
    pub source: String,
    /// Installed when the pack is applied.
    pub required: bool,
    pub license: Option<String>,
    /// Whether this project may redistribute the package. Every entry is fetched by the operator,
    /// never bundled, so this stays informational.
    pub redistributable: bool,
    pub description: String,
    pub homepage: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackManifest {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    pub dsh_range: String,
    pub description: String,
    #[serde(default)]
    pub notes: Vec<String>,
    pub entries: Vec<PackEntry>,
}

/// A manifest entry resolved against one profile on disk.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackEntryStatus {
    pub name: String,
    pub version: String,
    pub source: String,
    pub required: bool,
    pub license: Option<String>,
    pub redistributable: bool,
    pub description: String,
    pub homepage: Option<String>,
    /// Declared in the profile's `package.json`.
    pub installed: bool,
    /// The version the profile declares, when it declares one.
    pub installed_version: Option<String>,
    /// `missing` | `installed` | `otherVersion` | `installedElsewhere`.
    pub state: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackOverview {
    pub id: String,
    pub name: String,
    pub version: String,
    pub dsh_range: String,
    pub description: String,
    pub notes: Vec<String>,
    /// The DSH version this app found on the machine.
    pub dsh_version: Option<String>,
    /// False when the installed DSH falls outside `dshRange`.
    pub compatible: bool,
    pub profile: String,
    /// True when the profile is one this app created and may modify.
    pub managed_profile: bool,
    pub entries: Vec<PackEntryStatus>,
    pub warnings: Vec<String>,
}

/// What a completed install or removal did, in the words of the CLI.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackActionResult {
    pub name: String,
    pub installed: bool,
    pub log: String,
}

/// Manifest schema this build understands. A newer manifest is refused rather than half-read.
const SUPPORTED_MANIFEST_SCHEMA: u32 = 1;

fn parse_manifest() -> Result<PackManifest, String> {
    let manifest: PackManifest = serde_json::from_str(MANIFEST)
        .map_err(|e| format!("the bundled pack manifest is invalid: {e}"))?;
    if manifest.schema_version > SUPPORTED_MANIFEST_SCHEMA {
        return Err(format!(
            "The bundled pack manifest uses schema {}, but this build understands schema {} at most.",
            manifest.schema_version, SUPPORTED_MANIFEST_SCHEMA
        ));
    }
    Ok(manifest)
}

fn declared_dependencies(
    profile_dir: &Path,
) -> (serde_json::Map<String, serde_json::Value>, Vec<String>) {
    let text = fs::read_to_string(profile_dir.join("package.json")).unwrap_or_default();
    let parsed: serde_json::Value = serde_json::from_str(&text).unwrap_or(serde_json::Value::Null);
    let deps = parsed
        .get("dependencies")
        .and_then(|value| value.as_object())
        .cloned()
        .unwrap_or_default();
    let bundles = parsed
        .get("dsh")
        .and_then(|dsh| dsh.get("profile"))
        .and_then(|profile| profile.get("bundles"))
        .and_then(|bundles| bundles.as_array())
        .map(|bundles| {
            bundles
                .iter()
                .filter_map(|value| value.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    (deps, bundles)
}

/// Describe the pack against one profile. Read-only.
pub fn overview(profile: &str, dsh_version: Option<&str>) -> Result<PackOverview, String> {
    overview_in(&profiles::dsh_home(), profile, dsh_version)
}

/// `overview` with an explicit DSH home, so tests never have to mutate process environment.
pub fn overview_in(
    home: &Path,
    profile: &str,
    dsh_version: Option<&str>,
) -> Result<PackOverview, String> {
    let manifest = parse_manifest()?;
    let profile_dir = home.join("profiles").join(profile);
    let (deps, bundles) = declared_dependencies(&profile_dir);
    let managed = profile.starts_with(profiles::MANAGED_PROFILE_PREFIX);

    let mut warnings = Vec::new();
    if !profile_dir.is_dir() {
        warnings.push(format!(
            "Profile `{profile}` does not exist on this machine."
        ));
    } else if !bundles
        .iter()
        .any(|bundle| bundle == profiles::WEB_APP_BUNDLE)
    {
        warnings.push(format!(
            "Profile `{profile}` has no web bundle, so it cannot be served through the desktop window."
        ));
    }
    if !managed {
        warnings.push(
            "This profile was not created by NAVIG Harness; the pack stays read-only for it."
                .to_string(),
        );
    }

    let compatible = match dsh_version {
        Some(version) => match (
            Version::parse(version),
            VersionReq::parse(&manifest.dsh_range),
        ) {
            (Ok(found), Ok(range)) => range.matches(&found),
            _ => false,
        },
        None => false,
    };

    let entries = manifest
        .entries
        .iter()
        .map(|entry| {
            let declared = deps.get(&entry.name).and_then(|value| value.as_str());
            let (state, installed_version) = match declared {
                None => ("missing", None),
                Some(spec) => {
                    let version = spec_version(spec);
                    let same = version.as_deref() == Some(entry.version.as_str())
                        || spec == entry.version
                        || spec.trim_start_matches('^') == entry.version;
                    (
                        if same { "installed" } else { "otherVersion" },
                        version.or_else(|| Some(spec.to_string())),
                    )
                }
            };
            PackEntryStatus {
                name: entry.name.clone(),
                version: entry.version.clone(),
                source: entry.source.clone(),
                required: entry.required,
                license: entry.license.clone(),
                redistributable: entry.redistributable,
                description: entry.description.clone(),
                homepage: entry.homepage.clone(),
                installed: declared.is_some(),
                installed_version,
                state: state.to_string(),
            }
        })
        .collect();

    Ok(PackOverview {
        id: manifest.id,
        name: manifest.name,
        version: manifest.version,
        dsh_range: manifest.dsh_range,
        description: manifest.description,
        notes: manifest.notes,
        dsh_version: dsh_version.map(str::to_string),
        compatible,
        profile: profile.to_string(),
        managed_profile: managed,
        entries,
        warnings,
    })
}

/// `^0.6.29`, `~1.4.1`, `0.6.29` all describe the same declared version for our purposes.
fn spec_version(spec: &str) -> Option<String> {
    let trimmed = spec.trim_start_matches(['^', '~', '=', 'v']).trim();
    if trimmed.is_empty()
        || trimmed == "*"
        || trimmed.starts_with("file:")
        || trimmed.starts_with("link:")
    {
        return None;
    }
    Version::parse(trimmed).ok().map(|v| v.to_string())
}

fn require_managed(profile: &str) -> Result<String, String> {
    if !profile.starts_with(profiles::MANAGED_PROFILE_PREFIX) {
        return Err(format!(
            "`{profile}` is not a NAVIG-managed profile; only profiles prefixed `{}` may be changed.",
            profiles::MANAGED_PROFILE_PREFIX
        ));
    }
    let dir = profiles::dsh_home().join("profiles").join(profile);
    if !dir.is_dir() {
        return Err(format!("Profile `{profile}` does not exist."));
    }
    Ok(profile.to_string())
}

fn entry(name: &str) -> Result<PackEntry, String> {
    parse_manifest()?
        .entries
        .into_iter()
        .find(|entry| entry.name == name)
        .ok_or_else(|| format!("`{name}` is not part of the NAVIG pack."))
}

#[cfg(windows)]
fn quiet(command: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;
    command.creation_flags(0x0800_0000)
}

#[cfg(not(windows))]
fn quiet(command: &mut Command) -> &mut Command {
    command
}

fn tail_of(path: &Path) -> String {
    let Ok(bytes) = fs::read(path) else {
        return String::new();
    };
    let start = bytes.len().saturating_sub(LOG_TAIL_BYTES as usize);
    String::from_utf8_lossy(&bytes[start..]).trim().to_string()
}

/// Run the upstream plugin CLI with typed arguments and a hard deadline.
///
/// Output goes to a log file rather than a pipe: a chatty pnpm install can fill a pipe buffer and
/// deadlock a process we are waiting on.
fn run_plugin_cli(profile: &str, args: &[&str]) -> Result<String, String> {
    let install = profiles::locate()?;
    let log_dir = profiles::dsh_home().join("logs");
    let _ = fs::create_dir_all(&log_dir);
    let log_path = log_dir.join(format!("navig-harness-plugin-{}.log", crate::now_ms()));
    let log = fs::File::create(&log_path)
        .map_err(|e| format!("could not create {}: {e}", log_path.display()))?;
    let log_err = log
        .try_clone()
        .map_err(|e| format!("could not open the plugin log: {e}"))?;

    let mut command = Command::new(&install.node);
    command
        .arg(&install.bin)
        .arg("plugin")
        .arg("--profile")
        .arg(profile)
        .args(args);
    command
        .env("DSH_HOME", profiles::dsh_home())
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(log_err));
    let mut child = quiet(&mut command)
        .spawn()
        .map_err(|e| format!("could not start the DSH plugin command: {e}"))?;

    let deadline = Instant::now() + INSTALL_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let output = tail_of(&log_path);
                if status.success() {
                    return Ok(output);
                }
                let detail = if output.is_empty() {
                    format!("the plugin command exited with {status}")
                } else {
                    output
                };
                return Err(format!(
                    "The DSH plugin command failed. {detail}\nLog: {}",
                    log_path.display()
                ));
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!(
                        "The plugin command did not finish within {} seconds. Log: {}",
                        INSTALL_TIMEOUT.as_secs(),
                        log_path.display()
                    ));
                }
                std::thread::sleep(Duration::from_millis(150));
            }
            Err(e) => return Err(format!("could not wait for the plugin command: {e}")),
        }
    }
}

fn verify_declared(profile: &str, name: &str, expected_present: bool) -> Result<(), String> {
    let (deps, _) = declared_dependencies(&profiles::dsh_home().join("profiles").join(profile));
    let present = deps.contains_key(name);
    if expected_present && !present {
        return Err(format!(
            "The plugin command reported success, but `{name}` is still not declared in `{profile}/package.json`."
        ));
    }
    if !expected_present && present {
        return Err(format!(
            "The plugin command reported success, but `{name}` is still declared in `{profile}/package.json`."
        ));
    }
    Ok(())
}

/// Install one manifest entry into a managed profile.
///
/// `-w` is not optional. Every DSH profile carries a `pnpm-workspace.yaml` (`packages: ['.']`), so it
/// *is* a pnpm workspace root, and pnpm refuses a dependency change to a workspace root without
/// `-w`/`--workspace-root` (`ERR_PNPM_ADDING_TO_ROOT`). Measured against the installed CLI on
/// 2026-11-28: without the flag the plugin command exits non-zero and nothing is installed.
pub fn install(profile: &str, name: &str) -> Result<PackActionResult, String> {
    let profile = require_managed(profile)?;
    let entry = entry(name)?;
    let spec = format!("{}@{}", entry.name, entry.version);
    let log = run_plugin_cli(&profile, &["add", "-w", spec.as_str()])?;
    verify_declared(&profile, &entry.name, true)?;
    Ok(PackActionResult {
        name: entry.name,
        installed: true,
        log,
    })
}

/// Remove one manifest entry from a managed profile. Never touches anything else in the profile.
pub fn remove(profile: &str, name: &str) -> Result<PackActionResult, String> {
    let profile = require_managed(profile)?;
    let entry = entry(name)?;
    let log = run_plugin_cli(&profile, &["remove", "-w", entry.name.as_str()])?;
    verify_declared(&profile, &entry.name, false)?;
    Ok(PackActionResult {
        name: entry.name,
        installed: false,
        log,
    })
}

/// Install every required entry. Entries that are already present are skipped, so applying twice is
/// harmless and a partially applied pack can be completed.
pub fn apply(profile: &str) -> Result<Vec<PackActionResult>, String> {
    let profile = require_managed(profile)?;
    let runtime = profiles::locate()?;
    let overview = overview(&profile, runtime.version.as_deref())?;
    let mut done = Vec::new();
    for status in overview
        .entries
        .iter()
        .filter(|entry| entry.required && !entry.installed)
    {
        done.push(install(&profile, &status.name)?);
    }
    Ok(done)
}

/// Write the pack manifest beside the app data so a support request can attach it verbatim.
pub fn export_copy(dir: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    let path = dir.join("navig-default.pack.json");
    let mut file =
        fs::File::create(&path).map_err(|e| format!("could not write {}: {e}", path.display()))?;
    file.write_all(MANIFEST.as_bytes())
        .map_err(|e| format!("could not write {}: {e}", path.display()))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bundled_manifest_parses_and_is_internally_consistent() {
        let manifest = parse_manifest().expect("manifest parses");
        assert_eq!(manifest.id, "navig-default");
        assert!(!manifest.entries.is_empty());
        assert!(VersionReq::parse(&manifest.dsh_range).is_ok());
        for entry in &manifest.entries {
            assert!(!entry.name.is_empty());
            assert!(Version::parse(&entry.version).is_ok(), "{}", entry.version);
            assert!(!entry.description.is_empty());
        }
    }

    #[test]
    fn the_declared_range_accepts_the_installed_runtime_and_rejects_a_later_prerelease() {
        let manifest = parse_manifest().unwrap();
        let range = VersionReq::parse(&manifest.dsh_range).unwrap();
        assert!(range.matches(&Version::parse("0.2.0-rc.2").unwrap()));
        // npm's prerelease rule: a later patch prerelease is outside this range on purpose, so the
        // pack is reported as incompatible instead of silently installing into an untested runtime.
        assert!(!range.matches(&Version::parse("0.2.1-rc.2").unwrap()));
        assert!(!range.matches(&Version::parse("0.1.0").unwrap()));
    }

    #[test]
    fn an_unknown_entry_is_refused() {
        assert!(entry("not-a-real-plugin").is_err());
    }

    #[test]
    fn only_managed_profiles_are_writable() {
        assert!(require_managed("web").is_err());
        assert!(require_managed("desktop").is_err());
        // A managed name that does not exist is refused too, so a typo cannot create a profile.
        assert!(require_managed("navig-harness-does-not-exist-here").is_err());
    }

    #[test]
    fn versions_are_read_out_of_pnpm_style_specifiers() {
        assert_eq!(spec_version("^0.6.29").as_deref(), Some("0.6.29"));
        assert_eq!(spec_version("1.4.1").as_deref(), Some("1.4.1"));
        assert_eq!(spec_version("file:../elsewhere"), None);
        assert_eq!(spec_version("*"), None);
    }

    #[test]
    fn the_overview_reports_missing_entries_for_a_profile_without_dependencies() {
        let home = std::env::temp_dir().join(format!("navh-packs-{}", uuid::Uuid::new_v4()));
        let profile_dir = home.join("profiles").join("navig-harness-packtest");
        fs::create_dir_all(&profile_dir).unwrap();
        fs::write(
            profile_dir.join("package.json"),
            r#"{"name":"p","private":true,"dependencies":{},"dsh":{"profile":{"bundles":["@deepseek-ai/dsh-base","@deepseek-ai/dsh-web-app"]}}}"#,
        )
        .unwrap();

        let overview = overview_in(&home, "navig-harness-packtest", Some("0.2.0-rc.2")).unwrap();
        assert!(overview.managed_profile);
        assert!(overview.compatible);
        assert!(overview.entries.iter().all(|entry| !entry.installed));
        assert!(overview.warnings.is_empty(), "{:?}", overview.warnings);
        let required = overview
            .entries
            .iter()
            .filter(|entry| entry.required)
            .count();
        assert!(required >= 1);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn a_pack_outside_its_version_range_is_reported_as_incompatible() {
        let home = std::env::temp_dir().join(format!("navh-packs-{}", uuid::Uuid::new_v4()));
        let profile_dir = home.join("profiles").join("navig-harness-older");
        fs::create_dir_all(&profile_dir).unwrap();
        fs::write(
            profile_dir.join("package.json"),
            r#"{"name":"p","dsh":{"profile":{"bundles":["@deepseek-ai/dsh-base","@deepseek-ai/dsh-web-app"]}}}"#,
        )
        .unwrap();
        let overview = overview_in(&home, "navig-harness-older", Some("0.2.1-rc.2")).unwrap();
        assert!(!overview.compatible);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn a_foreign_profile_is_reported_as_unmanaged() {
        let home = std::env::temp_dir().join(format!("navh-packs-{}", uuid::Uuid::new_v4()));
        let profile_dir = home.join("profiles").join("lab");
        fs::create_dir_all(&profile_dir).unwrap();
        fs::write(
            profile_dir.join("package.json"),
            r#"{"name":"p","dsh":{"profile":{"bundles":["@deepseek-ai/dsh-base","@deepseek-ai/dsh-web-app"]}}}"#,
        )
        .unwrap();
        let overview = overview_in(&home, "lab", Some("0.2.0-rc.2")).unwrap();
        assert!(!overview.managed_profile);
        assert_eq!(overview.warnings.len(), 1);
        let _ = fs::remove_dir_all(&home);
    }

    /// The one path that cannot run in the ordinary suite: it asks npm for a real plugin, which needs
    /// network access and a minute of pnpm work. It runs against a **throwaway `DSH_HOME`**, so the
    /// operator's real profile tree is never touched, and it is `#[ignore]`d so a normal `cargo test`
    /// stays offline and fast.
    ///
    /// Run it with: `cargo test -- --ignored pack_install_round_trips_against_npm`
    #[test]
    #[ignore = "installs a real plugin from npm into a temporary DSH_HOME"]
    fn pack_install_round_trips_against_npm() {
        let home = std::env::temp_dir().join(format!("navh-pack-e2e-{}", uuid::Uuid::new_v4()));
        let profile = "navig-harness-packcheck";
        let profile_dir = home.join("profiles").join(profile);
        fs::create_dir_all(&profile_dir).unwrap();
        fs::write(
            profile_dir.join("package.json"),
            format!(
                r#"{{"name":"dsh-profile-{profile}","private":true,"dependencies":{{}},"dsh":{{"profile":{{"bundles":["@deepseek-ai/dsh-base","@deepseek-ai/dsh-web-app"]}}}}}}"#
            ),
        )
        .unwrap();
        fs::write(profile_dir.join("cordis.patch.yml"), "[]\n").unwrap();
        // The same content `profiles::create` writes: the profile is a pnpm workspace of itself.
        fs::write(
            profile_dir.join("pnpm-workspace.yaml"),
            "packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n",
        )
        .unwrap();

        let previous = std::env::var_os("DSH_HOME");
        std::env::set_var("DSH_HOME", &home);

        let result = (|| -> Result<(), String> {
            let overview = overview(profile, Some("0.2.0-rc.2"))?;
            assert!(overview.managed_profile);
            assert!(!overview.entries.is_empty());

            let name = "dsh-notify-me";
            let installed = install(profile, name)?;
            assert!(installed.installed);
            let declared = declared_dependencies(&profile_dir).0;
            assert!(
                declared.contains_key(name),
                "package.json must declare {name} after install, got {declared:?}"
            );

            let removed = remove(profile, name)?;
            assert!(!removed.installed);
            let after = declared_dependencies(&profile_dir).0;
            assert!(
                !after.contains_key(name),
                "package.json must not declare {name} after removal, got {after:?}"
            );
            Ok(())
        })();

        match previous {
            Some(value) => std::env::set_var("DSH_HOME", value),
            None => std::env::remove_var("DSH_HOME"),
        }
        let _ = fs::remove_dir_all(&home);

        if let Err(error) = result {
            panic!("pack install round trip failed: {error}");
        }
    }
}
