//! Local DSH profile discovery and managed profile creation.
//!
//! A profile is a directory under `$DSH_HOME/profiles/<name>` holding `package.json` (whose
//! `dsh.profile.bundles` list decides which application the profile boots), `cordis.patch.yml`,
//! and `pnpm-workspace.yaml`. Only profiles whose bundles include `@deepseek-ai/dsh-web-app` can be
//! served through `dsh web`, so the launcher refuses the others instead of guessing.
//!
//! Discovery is read-only. Creation only ever writes into a directory that does not exist yet.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const WEB_APP_BUNDLE: &str = "@deepseek-ai/dsh-web-app";
pub const BASE_BUNDLE: &str = "@deepseek-ai/dsh-base";
/// Profiles created by this app are prefixed so they stay recognisable in DSH's own UI.
pub const MANAGED_PROFILE_PREFIX: &str = "navig-harness-";

/// The patch layer template DSH itself writes for a fresh profile.
pub const PROFILE_PATCH_TEMPLATE: &str =
    "# Your patch layer for this dsh profile, applied after every bundle layer:\n\
# a top-level YAML array of loader patch entries (id-targeted config\n\
# overrides, disables, and insert lists; `!!js` expressions allowed).\n\
[]\n";

/// `packages:/- .` plus pnpm's linker settings, exactly as DSH writes them.
pub const PROFILE_PNPM_WORKSPACE: &str =
    "packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileSummary {
    pub name: String,
    pub path: String,
    /// Whether the profile can be served by `dsh web`.
    pub web_capable: bool,
    pub bundles: Vec<String>,
    pub dependencies: usize,
    pub managed: bool,
    /// A profile this app must never launch (the Electron app owns it).
    pub reserved: bool,
    pub patch_bytes: u64,
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DshInstall {
    pub node: String,
    pub bin: String,
    pub version: Option<String>,
    pub home: String,
}

/// `$DSH_HOME` if set, otherwise the default `~/.dsh` that DSH itself resolves.
pub fn dsh_home() -> PathBuf {
    if let Some(value) = std::env::var_os("DSH_HOME") {
        let path = PathBuf::from(value);
        if !path.as_os_str().is_empty() {
            return path;
        }
    }
    let profile = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_default();
    profile.join(".dsh")
}

fn read_json(path: &Path) -> Option<serde_json::Value> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

/// List the profiles DSH would see, without booting anything.
pub fn discover(home: &Path) -> Vec<ProfileSummary> {
    let root = home.join("profiles");
    let mut out = Vec::new();
    let entries = match fs::read_dir(&root) {
        Ok(entries) => entries,
        Err(_) => return out,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = match path.file_name().and_then(|n| n.to_str()) {
            Some(name) => name.to_string(),
            None => continue,
        };
        let package = read_json(&path.join("package.json"));
        let mut problem = None;
        let mut bundles: Vec<String> = Vec::new();
        let mut dependencies = 0usize;
        match &package {
            Some(value) => {
                bundles = value
                    .get("dsh")
                    .and_then(|dsh| dsh.get("profile"))
                    .and_then(|profile| profile.get("bundles"))
                    .and_then(|bundles| bundles.as_array())
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(|item| item.as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default();
                dependencies = value
                    .get("dependencies")
                    .and_then(|deps| deps.as_object())
                    .map(|deps| deps.len())
                    .unwrap_or(0);
            }
            None => problem = Some("package.json is missing or unreadable".to_string()),
        }
        let patch = fs::metadata(path.join("cordis.patch.yml"))
            .map(|meta| meta.len())
            .unwrap_or(0);
        let web_capable = bundles.iter().any(|bundle| bundle == WEB_APP_BUNDLE);
        out.push(ProfileSummary {
            name: name.clone(),
            path: path.display().to_string(),
            web_capable,
            bundles,
            dependencies,
            managed: name.starts_with(MANAGED_PROFILE_PREFIX),
            reserved: name == "desktop",
            patch_bytes: patch,
            problem,
        });
    }
    out.sort_by(|a, b| {
        b.web_capable
            .cmp(&a.web_capable)
            .then_with(|| a.reserved.cmp(&b.reserved))
            .then_with(|| a.name.cmp(&b.name))
    });
    out
}

/// Turn an operator-supplied label into a managed profile name.
///
/// The label is a display string ("Lab Two"), so it is slugified first: anything outside
/// `[a-z0-9-_]` becomes a single `-`. DSH profile directories are directory names, so
/// refusing every label with a space would be hostile; the resulting name is what lands on disk.
pub fn managed_name(raw: &str) -> Result<String, String> {
    let mut slug = String::new();
    for ch in raw.trim().to_ascii_lowercase().chars() {
        let keep = ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_';
        if keep {
            slug.push(ch);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_matches('-').to_string();
    if slug.is_empty() {
        return Err("Enter a profile name using letters or digits.".to_string());
    }
    if slug == "desktop" || slug == "web" || slug == "headless" {
        return Err(format!("`{slug}` is a reserved DSH profile name."));
    }
    let name = if slug.starts_with(MANAGED_PROFILE_PREFIX) {
        slug
    } else {
        format!("{MANAGED_PROFILE_PREFIX}{slug}")
    };
    if name.len() > 48 {
        return Err("Keep the profile name under 48 characters.".to_string());
    }
    Ok(name)
}

/// Create a web-capable profile. Refuses to touch an existing profile directory.
pub fn create(home: &Path, raw_name: &str) -> Result<ProfileSummary, String> {
    let name = managed_name(raw_name)?;
    let dir = home.join("profiles").join(&name);
    if dir.exists() {
        return Err(format!(
            "A profile named `{name}` already exists; choose another name."
        ));
    }
    fs::create_dir_all(&dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;

    let package = serde_json::json!({
        "name": format!("dsh-profile-{name}"),
        "private": true,
        "dependencies": {},
        "dsh": { "profile": { "bundles": [BASE_BUNDLE, WEB_APP_BUNDLE] } }
    });
    let encoded = serde_json::to_string_pretty(&package).map_err(|e| e.to_string())?;
    write_new(&dir.join("package.json"), &format!("{encoded}\n"))?;
    write_new(&dir.join("cordis.patch.yml"), PROFILE_PATCH_TEMPLATE)?;
    write_new(&dir.join("pnpm-workspace.yaml"), PROFILE_PNPM_WORKSPACE)?;

    let bundles = vec![BASE_BUNDLE.to_string(), WEB_APP_BUNDLE.to_string()];
    Ok(ProfileSummary {
        name,
        path: dir.display().to_string(),
        web_capable: true,
        bundles,
        dependencies: 0,
        managed: true,
        reserved: false,
        patch_bytes: PROFILE_PATCH_TEMPLATE.len() as u64,
        problem: None,
    })
}

fn write_new(path: &Path, contents: &str) -> Result<(), String> {
    if path.exists() {
        return Ok(());
    }
    fs::write(path, contents).map_err(|e| format!("could not write {}: {e}", path.display()))
}

/// Known install locations for the `@deepseek-ai/dsh` CLI, tried in order.
fn bin_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(explicit) = std::env::var_os("NAVIG_HARNESS_DSH_BIN") {
        out.push(PathBuf::from(explicit));
    }
    let suffix = Path::new("node_modules")
        .join("@deepseek-ai")
        .join("dsh")
        .join("lib")
        .join("bin.js");
    // Next to the running `node` binary (nvm-windows, standard installs).
    if let Ok(node) = which_node() {
        if let Some(dir) = Path::new(&node).parent() {
            out.push(dir.join(&suffix));
        }
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        out.push(PathBuf::from(appdata).join("npm").join(&suffix));
    }
    if let Some(program_files) = std::env::var_os("ProgramFiles") {
        out.push(PathBuf::from(program_files).join("nodejs").join(&suffix));
    }
    out.push(PathBuf::from(r"C:\Program Files\nvm4w\nodejs").join(&suffix));
    out
}

fn which_node() -> Result<String, String> {
    let output = std::process::Command::new("node")
        .arg("--version")
        .creation_flags_no_window()
        .output()
        .map_err(|e| format!("`node` is not on PATH ({e}). Install Node.js 20+."))?;
    if !output.status.success() {
        return Err("`node` is on PATH but does not run.".to_string());
    }
    let path = std::process::Command::new("where")
        .arg("node")
        .creation_flags_no_window()
        .output()
        .ok()
        .and_then(|out| {
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .next()
                .map(|line| line.trim().to_string())
        })
        .filter(|line| !line.is_empty())
        .ok_or_else(|| "could not resolve the node executable path".to_string())?;
    Ok(path)
}

/// Locate the installed DSH CLI. Never guesses a version: `--version` is asked.
pub fn locate() -> Result<DshInstall, String> {
    let node = which_node()?;
    let mut tried = Vec::new();
    for candidate in bin_candidates() {
        if !candidate.is_file() {
            tried.push(candidate.display().to_string());
            continue;
        }
        let output = std::process::Command::new(&node)
            .arg(&candidate)
            .arg("--version")
            .creation_flags_no_window()
            .output()
            .map_err(|e| format!("could not run the DSH CLI: {e}"))?;
        let version = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if output.status.success() && !version.is_empty() {
            return Ok(DshInstall {
                node,
                bin: candidate.display().to_string(),
                version: Some(version),
                home: dsh_home().display().to_string(),
            });
        }
        tried.push(format!(
            "{} (did not report a version)",
            candidate.display()
        ));
    }
    Err(format!(
        "The DSH CLI (@deepseek-ai/dsh) was not found. Looked in: {}",
        tried.join("; ")
    ))
}

/// Verify a profile boots by asking DSH to render its default configuration.
///
/// This starts no server and needs no login token; it is the supported way to prove a profile's
/// bundles resolve.
pub fn verify(install: &DshInstall, profile: &str) -> Result<usize, String> {
    let output = std::process::Command::new(&install.node)
        .arg(&install.bin)
        .arg("--profile")
        .arg(profile)
        .arg("--dump-default-config")
        .creation_flags_no_window()
        .output()
        .map_err(|e| format!("could not run DSH: {e}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !output.status.success() {
        let tail = stderr
            .lines()
            .rev()
            .take(6)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join(" ");
        return Err(format!("DSH rejected the profile: {tail}"));
    }
    let lines = stdout.lines().count();
    if lines < 10 || !stdout.contains("@deepseek-ai/dsh-web-app") {
        return Err(
            "DSH rendered a configuration without the web app; the profile is not web-capable."
                .to_string(),
        );
    }
    Ok(lines)
}

#[cfg(windows)]
trait HiddenCommand {
    fn creation_flags_no_window(&mut self) -> &mut Self;
}

#[cfg(windows)]
impl HiddenCommand for std::process::Command {
    fn creation_flags_no_window(&mut self) -> &mut Self {
        use std::os::windows::process::CommandExt;
        self.creation_flags(0x0800_0000)
    }
}

#[cfg(not(windows))]
trait HiddenCommand {
    fn creation_flags_no_window(&mut self) -> &mut Self;
}

#[cfg(not(windows))]
impl HiddenCommand for std::process::Command {
    fn creation_flags_no_window(&mut self) -> &mut Self {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_home() -> PathBuf {
        std::env::temp_dir().join(format!("navh-profiles-{}", uuid::Uuid::new_v4()))
    }

    #[test]
    fn create_writes_the_documented_contract_and_never_overwrites() {
        let home = temp_home();
        let created = create(&home, "demo").unwrap();
        assert_eq!(created.name, "navig-harness-demo");
        assert!(created.web_capable);
        let dir = home.join("profiles").join("navig-harness-demo");
        let package = read_json(&dir.join("package.json")).unwrap();
        assert_eq!(
            package["dsh"]["profile"]["bundles"],
            serde_json::json!(["@deepseek-ai/dsh-base", "@deepseek-ai/dsh-web-app"])
        );
        assert_eq!(
            fs::read_to_string(dir.join("cordis.patch.yml")).unwrap(),
            PROFILE_PATCH_TEMPLATE
        );
        assert!(dir.join("pnpm-workspace.yaml").exists());

        // Second creation must refuse rather than rewrite.
        let err = create(&home, "demo").unwrap_err();
        assert!(err.contains("already exists"), "{err}");
        assert_eq!(
            fs::read_to_string(dir.join("cordis.patch.yml")).unwrap(),
            PROFILE_PATCH_TEMPLATE
        );
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn names_are_prefixed_and_validated() {
        assert_eq!(managed_name("Lab Two").unwrap(), "navig-harness-lab-two");
        assert!(managed_name("  ").is_err());
        assert!(managed_name("desktop").is_err());
        assert_eq!(managed_name("lab_two").unwrap(), "navig-harness-lab_two");
        assert_eq!(
            managed_name("navig-harness-demo").unwrap(),
            "navig-harness-demo"
        );
        assert!(managed_name("ok-name")
            .unwrap()
            .starts_with(MANAGED_PROFILE_PREFIX));
        assert!(managed_name(&"x".repeat(60)).is_err());
    }

    #[test]
    fn discovery_flags_web_capability_and_reserved_profiles() {
        let home = temp_home();
        let profiles = home.join("profiles");
        fs::create_dir_all(profiles.join("web")).unwrap();
        fs::write(
            profiles.join("web").join("package.json"),
            r#"{"name":"p","dsh":{"profile":{"bundles":["@deepseek-ai/dsh-base","@deepseek-ai/dsh-web-app"]}}}"#,
        )
        .unwrap();
        fs::create_dir_all(profiles.join("headless")).unwrap();
        fs::write(
            profiles.join("headless").join("package.json"),
            r#"{"name":"p","dsh":{"profile":{"bundles":["@deepseek-ai/dsh-base","@deepseek-ai/dsh-headless"]}}}"#,
        )
        .unwrap();
        fs::create_dir_all(profiles.join("desktop")).unwrap();
        fs::write(profiles.join("desktop").join("package.json"), "{}").unwrap();
        fs::create_dir_all(profiles.join("broken")).unwrap();

        let found = discover(&home);
        let by_name = |n: &str| found.iter().find(|p| p.name == n).unwrap();
        assert!(by_name("web").web_capable);
        assert!(!by_name("headless").web_capable);
        assert!(by_name("desktop").reserved);
        assert!(by_name("broken").problem.is_some());
        assert_eq!(found[0].name, "web", "web-capable profiles sort first");
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn managed_detection_follows_the_prefix() {
        let home = temp_home();
        let profiles = home.join("profiles");
        fs::create_dir_all(profiles.join("navig-harness-x")).unwrap();
        fs::write(profiles.join("navig-harness-x").join("package.json"), "{}").unwrap();
        let found = discover(&home);
        assert!(found
            .iter()
            .any(|p| p.name == "navig-harness-x" && p.managed));
        let _ = fs::remove_dir_all(&home);
    }
}
