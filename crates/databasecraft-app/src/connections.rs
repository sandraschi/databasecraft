//! Saved connections: named SQLite files and database servers, persisted per user.
//!
//! Location: `connections.json` next to `recent.json` (see [`crate::recent::config_file`]).
//! Passwords are never saved; opening a server entry asks for one.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Where a saved connection points.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Target {
    /// A SQLite / .dbcraft file.
    Sqlite { path: String },
    /// A PostgreSQL-compatible server (PostgreSQL, Doltgres).
    Server {
        host: String,
        port: String,
        database: String,
        user: String,
        /// libpq `sslmode`; empty means the default (encrypt if the server offers it).
        #[serde(default)]
        tls: String,
        /// PEM file of a private CA, or empty.
        #[serde(default)]
        ca_file: String,
    },
}

impl Target {
    /// One line for the list: the file path, or `user@host:port/database`.
    pub fn describe(&self) -> String {
        match self {
            Target::Sqlite { path } => path.clone(),
            Target::Server {
                host,
                port,
                database,
                user,
                ..
            } => format!("{user}@{host}:{port}/{database}"),
        }
    }

    /// A name to suggest when saving: the file stem, or the database name.
    pub fn suggested_name(&self) -> String {
        match self {
            Target::Sqlite { path } => Path::new(path)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.clone()),
            Target::Server { database, host, .. } => format!("{database} on {host}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedConnection {
    pub name: String,
    #[serde(flatten)]
    pub target: Target,
}

/// Per-user file for the saved list, if a config directory can be found.
pub fn config_file() -> Option<PathBuf> {
    crate::recent::config_file().map(|f| f.with_file_name("connections.json"))
}

/// Load the list. Entries whose file is missing stay: the view says so.
pub fn load_from(file: &Path) -> Vec<SavedConnection> {
    std::fs::read_to_string(file)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save_to(file: &Path, list: &[SavedConnection]) -> std::io::Result<()> {
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(list).map_err(std::io::Error::other)?;
    std::fs::write(file, json)
}

/// Add `conn`, or replace the entry with the same name (case ignored).
pub fn upsert(list: &mut Vec<SavedConnection>, conn: SavedConnection) {
    match list
        .iter_mut()
        .find(|c| c.name.eq_ignore_ascii_case(&conn.name))
    {
        Some(existing) => *existing = conn,
        None => list.push(conn),
    }
}

/// Remove the entry called `name`; true if there was one.
pub fn remove(list: &mut Vec<SavedConnection>, name: &str) -> bool {
    let before = list.len();
    list.retain(|c| c.name != name);
    list.len() != before
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, path: &str) -> SavedConnection {
        SavedConnection {
            name: name.into(),
            target: Target::Sqlite { path: path.into() },
        }
    }

    #[test]
    fn upsert_replaces_by_name_and_remove_works() {
        let mut list = Vec::new();
        upsert(&mut list, file("Sales", "a.db"));
        upsert(&mut list, file("HR", "b.db"));
        upsert(&mut list, file("sales", "c.db"));
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].target.describe(), "c.db");
        assert!(remove(&mut list, "HR"));
        assert!(!remove(&mut list, "HR"));
        assert_eq!(list.len(), 1);
    }

    #[test]
    fn server_entries_saved_before_tls_still_load() -> Result<(), serde_json::Error> {
        let old =
            r#"[{"name":"DW","kind":"server","host":"h","port":"5432","database":"d","user":"u"}]"#;
        let list: Vec<SavedConnection> = serde_json::from_str(old)?;
        assert!(matches!(&list[0].target, Target::Server { tls, .. } if tls.is_empty()));
        Ok(())
    }

    #[test]
    fn save_and_load_roundtrip_without_password() -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("dbcraft-conns-{}", std::process::id()));
        let path = dir.join("connections.json");
        let list = vec![
            file("Local", "C:/data/local.dbcraft"),
            SavedConnection {
                name: "Warehouse".into(),
                target: Target::Server {
                    host: "10.0.0.5".into(),
                    port: "5432".into(),
                    database: "dw".into(),
                    user: "report".into(),
                    tls: "verify-full".into(),
                    ca_file: "C:/certs/ca.pem".into(),
                },
            },
        ];
        save_to(&path, &list)?;
        let text = std::fs::read_to_string(&path)?;
        assert!(!text.to_lowercase().contains("password"));
        assert_eq!(load_from(&path), list);
        assert_eq!(list[1].target.describe(), "report@10.0.0.5:5432/dw");
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }
}
