//! Storage used by an open database file, and the space left on its drive.

use crate::{Backend, DatabaseStore, StoreError};
use serde::Serialize;
use std::path::Path;

/// Sizes in bytes of a database file, its write-ahead log and its drive's free space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct DiskUsage {
    pub db_bytes: u64,
    /// 0 when there is no write-ahead log.
    pub wal_bytes: u64,
    /// Space this user may still fill. `None` when the system does not tell.
    pub free_bytes: Option<u64>,
}

impl DatabaseStore {
    /// Measure the open database file. `None` for in-memory and server databases.
    pub fn disk_usage(&self) -> Result<Option<DiskUsage>, StoreError> {
        if matches!(self.backend, Backend::Postgres(_)) {
            return Ok(None);
        }
        let path = match self.sqlite()?.path() {
            Some(p) if !p.is_empty() => p.to_string(),
            _ => return Ok(None),
        };
        let db = std::fs::metadata(&path)
            .map_err(|_| StoreError::NotFound(format!("database file '{path}' does not exist")))?;
        Ok(Some(DiskUsage {
            db_bytes: db.len(),
            wal_bytes: std::fs::metadata(format!("{path}-wal")).map_or(0, |m| m.len()),
            free_bytes: Path::new(&path).parent().and_then(free_bytes),
        }))
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn free_bytes(dir: &Path) -> Option<u64> {
    fs4::available_space(dir).ok()
}

#[cfg(target_arch = "wasm32")]
fn free_bytes(_dir: &Path) -> Option<u64> {
    None
}
