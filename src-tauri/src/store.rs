//! Versioned, atomic persistence for non-secret configuration.
//!
//! `state.json` is written through a temporary file plus rename, and the previous good file is
//! kept as `state.json.bak`. A file we cannot read is quarantined (never deleted) and the backup
//! is tried, so a crash mid-write cannot destroy the operator's connections.

use crate::endpoint;
use crate::model::{
    AppState, Connection, ConnectionKind, HealthState, HealthStatus, LegacyImport, SCHEMA_VERSION,
};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct LoadReport {
    pub state: AppState,
    /// Set when the primary file was unusable and something else was used.
    pub recovery: Option<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// The application-data directory that holds the settings file and its backups.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn state_path(&self) -> PathBuf {
        self.dir.join("state.json")
    }

    pub fn backup_path(&self) -> PathBuf {
        self.dir.join("state.json.bak")
    }

    fn stamp(&self, prefix: &str) -> PathBuf {
        self.dir.join(format!("{prefix}-{}.json", crate::now_ms()))
    }

    pub fn load(&self) -> LoadReport {
        let mut warnings = Vec::new();
        let _ = fs::create_dir_all(&self.dir);

        let primary = fs::read_to_string(self.state_path());
        let text = match primary {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                // No primary file: fall back to the backup if one exists.
                match fs::read_to_string(self.backup_path()) {
                    Ok(text) => {
                        warnings.push("state.json was missing; loaded state.json.bak.".to_string());
                        text
                    }
                    Err(_) => {
                        return LoadReport {
                            state: AppState::default(),
                            recovery: None,
                            warnings,
                        }
                    }
                }
            }
            Err(err) => {
                warnings.push(format!("state.json could not be read: {err}"));
                return LoadReport {
                    state: AppState::default(),
                    recovery: None,
                    warnings,
                };
            }
        };

        match serde_json::from_str::<Value>(&text) {
            Ok(value) => match self.migrate(value) {
                Ok(state) => LoadReport {
                    state,
                    recovery: None,
                    warnings,
                },
                Err(reason) => self.recover(reason, warnings),
            },
            Err(err) => self.recover(
                format!("state.json is not valid JSON ({err}); it was quarantined."),
                warnings,
            ),
        }
    }

    /// Quarantine the unusable primary file, then try the backup, then fall back to defaults.
    fn recover(&self, reason: String, mut warnings: Vec<String>) -> LoadReport {
        warnings.push(reason);
        let quarantined = self.stamp("state.corrupt");
        if fs::rename(self.state_path(), &quarantined).is_ok() {
            warnings.push(format!(
                "The unusable file was kept at {}.",
                quarantined.display()
            ));
        }
        if let Ok(text) = fs::read_to_string(self.backup_path()) {
            if let Ok(value) = serde_json::from_str::<Value>(&text) {
                if let Ok(state) = self.migrate(value) {
                    warnings
                        .push("Recovered the previous good state from state.json.bak.".to_string());
                    return LoadReport {
                        state,
                        recovery: Some("state.json.bak".to_string()),
                        warnings,
                    };
                }
            }
        }
        LoadReport {
            state: AppState::default(),
            recovery: None,
            warnings,
        }
    }

    /// Bring an on-disk document up to the current schema. A document written by a newer version
    /// is quarantined instead of being silently downgraded.
    fn migrate(&self, value: Value) -> Result<AppState, String> {
        let found = value
            .get("schemaVersion")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        if found > u64::from(SCHEMA_VERSION) {
            let quarantined = self.stamp("state.future");
            let _ = fs::rename(self.state_path(), &quarantined);
            return Err(format!(
                "state.json was written by a newer NAVIG Harness (schema {found} > {SCHEMA_VERSION}) and was kept at {}.",
                quarantined.display()
            ));
        }
        let mut state: AppState = serde_json::from_value(value)
            .map_err(|e| format!("state.json does not match the current schema ({e})."))?;
        state.schema_version = SCHEMA_VERSION;
        Ok(state)
    }

    pub fn save(&self, state: &AppState) -> Result<(), String> {
        fs::create_dir_all(&self.dir)
            .map_err(|e| format!("could not create {}: {e}", self.dir.display()))?;
        let json =
            serde_json::to_vec_pretty(state).map_err(|e| format!("could not encode state: {e}"))?;
        let tmp = self.dir.join("state.json.tmp");
        {
            use std::io::Write;
            let mut file = fs::File::create(&tmp)
                .map_err(|e| format!("could not open state.json.tmp: {e}"))?;
            file.write_all(&json)
                .map_err(|e| format!("could not write state.json.tmp: {e}"))?;
            file.write_all(b"\n")
                .map_err(|e| format!("could not write state.json.tmp: {e}"))?;
            file.sync_all()
                .map_err(|e| format!("could not flush state.json.tmp: {e}"))?;
        }
        if self.state_path().exists() {
            let _ = fs::copy(self.state_path(), self.backup_path());
        }
        fs::rename(&tmp, self.state_path())
            .map_err(|e| format!("could not replace state.json: {e}"))?;
        Ok(())
    }

    /// Copy the legacy DSH Switch settings aside (non-destructive) and return them.
    fn legacy_settings(&self, local_appdata: &Path) -> Option<Value> {
        let source = local_appdata.join("dsh-switch").join("config.json");
        let text = fs::read_to_string(&source).ok()?;
        let backups = self.dir.join("backups");
        let _ = fs::create_dir_all(&backups);
        let _ = fs::write(backups.join("legacy-dsh-switch-config.json"), &text);
        serde_json::from_str(&text).ok()
    }

    /// Import the last target of the retired DSH Switch app exactly once.
    ///
    /// Only the URL is imported and it is explicitly unverified: the operator still has to test it.
    pub fn import_legacy(
        &self,
        state: &mut AppState,
        local_appdata: &Path,
    ) -> Option<LegacyImport> {
        if state.legacy.is_some() {
            return None;
        }
        let value = self.legacy_settings(local_appdata)?;
        let raw = value.get("lastUrl").and_then(Value::as_str)?.trim();
        if raw.is_empty() {
            return None;
        }
        // The legacy file stored targets like `https://code.miztizm.com/?app=dsh`; keep the target
        // and drop the query, which is not part of a DSH endpoint.
        let trimmed = raw.split(['?', '#']).next().unwrap_or(raw);
        let parsed = endpoint::parse(trimmed).ok()?;
        let kind = if endpoint::is_loopback(&parsed.url) {
            ConnectionKind::LocalExisting
        } else {
            ConnectionKind::RemoteDirect
        };
        let mut connection = Connection::new(kind, "Imported from DSH Switch");
        connection.endpoint = Some(endpoint::display(&parsed.url));
        connection.health = HealthStatus {
            state: HealthState::Unknown,
            checked_at: None,
            detail: Some("Imported from the retired DSH Switch; not verified yet.".to_string()),
        };
        connection.tags = vec!["imported".to_string()];
        let id = connection.id.clone();
        state.connections.push(connection);
        let import = LegacyImport {
            source: "dsh-switch/config.json".to_string(),
            imported_at: crate::now_ms(),
            connection_id: id,
            note: format!(
                "Imported the last target ({}) from the retired DSH Switch.",
                trimmed
            ),
        };
        state.legacy = Some(import.clone());
        Some(import)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Connection;

    fn temp_store() -> Store {
        let dir = std::env::temp_dir().join(format!("navig-harness-test-{}", uuid::Uuid::new_v4()));
        Store::new(dir)
    }

    #[test]
    fn save_then_load_round_trips() {
        let store = temp_store();
        let mut state = AppState::default();
        state
            .connections
            .push(Connection::new(ConnectionKind::LocalManaged, "Local web"));
        store.save(&state).unwrap();
        let loaded = store.load();
        assert_eq!(loaded.state.connections.len(), 1);
        assert_eq!(loaded.state.connections[0].name, "Local web");
        assert!(loaded.recovery.is_none());
        let _ = fs::remove_dir_all(store.dir());
    }

    #[test]
    fn previous_good_file_is_kept_as_backup() {
        let store = temp_store();
        let mut state = AppState::default();
        store.save(&state).unwrap();
        state
            .connections
            .push(Connection::new(ConnectionKind::RemoteDirect, "Remote"));
        store.save(&state).unwrap();
        let backup: AppState =
            serde_json::from_str(&fs::read_to_string(store.backup_path()).unwrap()).unwrap();
        assert!(backup.connections.is_empty());
        let _ = fs::remove_dir_all(store.dir());
    }

    #[test]
    fn malformed_primary_recovers_from_backup_and_quarantines_the_bad_file() {
        let store = temp_store();
        let mut state = AppState::default();
        state
            .connections
            .push(Connection::new(ConnectionKind::LocalManaged, "Kept"));
        store.save(&state).unwrap();
        // Create a second good save so a backup exists, then corrupt the primary.
        store.save(&state).unwrap();
        fs::write(store.state_path(), "{not json").unwrap();

        let loaded = store.load();
        assert_eq!(loaded.state.connections.len(), 1);
        assert_eq!(loaded.recovery.as_deref(), Some("state.json.bak"));
        let quarantined: Vec<_> = fs::read_dir(store.dir())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("state.corrupt-")
            })
            .collect();
        assert_eq!(quarantined.len(), 1, "the unusable file must be preserved");
        let _ = fs::remove_dir_all(store.dir());
    }

    #[test]
    fn malformed_primary_without_backup_starts_clean_but_preserves_the_file() {
        let store = temp_store();
        fs::create_dir_all(store.dir()).unwrap();
        fs::write(store.state_path(), "garbage").unwrap();
        let loaded = store.load();
        assert!(loaded.state.connections.is_empty());
        assert!(loaded.recovery.is_none());
        assert!(!loaded.warnings.is_empty());
        assert!(fs::read_dir(store.dir())
            .unwrap()
            .filter_map(Result::ok)
            .any(|e| e
                .file_name()
                .to_string_lossy()
                .starts_with("state.corrupt-")));
        let _ = fs::remove_dir_all(store.dir());
    }

    #[test]
    fn future_schema_is_quarantined_not_downgraded() {
        let store = temp_store();
        fs::create_dir_all(store.dir()).unwrap();
        fs::write(
            store.state_path(),
            format!("{{\"schemaVersion\":{}}}", SCHEMA_VERSION + 5),
        )
        .unwrap();
        let loaded = store.load();
        assert!(loaded.state.connections.is_empty());
        assert!(loaded
            .warnings
            .iter()
            .any(|w| w.contains("newer NAVIG Harness")));
        assert!(fs::read_dir(store.dir())
            .unwrap()
            .filter_map(Result::ok)
            .any(|e| e.file_name().to_string_lossy().starts_with("state.future-")));
        let _ = fs::remove_dir_all(store.dir());
    }

    #[test]
    fn legacy_import_happens_once_and_never_carries_a_query() {
        let store = temp_store();
        let local = std::env::temp_dir().join(format!("navh-legacy-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(local.join("dsh-switch")).unwrap();
        fs::write(
            local.join("dsh-switch").join("config.json"),
            "{\"last\":\"remote\",\"lastUrl\":\"https://code.miztizm.com/?app=dsh\"}",
        )
        .unwrap();

        let mut state = AppState::default();
        let import = store.import_legacy(&mut state, &local).expect("import");
        assert_eq!(state.connections.len(), 1);
        assert_eq!(
            state.connections[0].endpoint.as_deref(),
            Some("https://code.miztizm.com/")
        );
        assert_eq!(state.connections[0].kind, ConnectionKind::RemoteDirect);
        assert_eq!(import.connection_id, state.connections[0].id);
        assert!(store
            .dir()
            .join("backups")
            .join("legacy-dsh-switch-config.json")
            .exists());

        // Second run is a no-op.
        assert!(store.import_legacy(&mut state, &local).is_none());
        assert_eq!(state.connections.len(), 1);

        let _ = fs::remove_dir_all(store.dir());
        let _ = fs::remove_dir_all(&local);
    }
}
