//! Recently opened database files, persisted per user.
//!
//! Location: `%APPDATA%\DatabaseCraft\recent.json` on Windows, otherwise
//! `$XDG_CONFIG_HOME/DatabaseCraft/recent.json` or `~/.config/DatabaseCraft/recent.json`.
//! No machine-specific paths are baked in.

use std::path::{Path, PathBuf};

pub const MAX_RECENT: usize = 10;

/// Per-user config file for the recent list, if a config directory can be found.
pub fn config_file() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    };
    base.map(|b| b.join("DatabaseCraft").join("recent.json"))
}

/// Load the list, dropping entries whose files no longer exist.
pub fn load_from(file: &Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(file) else {
        return Vec::new();
    };
    let list: Vec<String> = serde_json::from_str(&text).unwrap_or_default();
    list.into_iter()
        .filter(|p| Path::new(p).is_file())
        .take(MAX_RECENT)
        .collect()
}

pub fn save_to(file: &Path, list: &[String]) -> std::io::Result<()> {
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(list).map_err(std::io::Error::other)?;
    std::fs::write(file, json)
}

fn same_path(a: &str, b: &str) -> bool {
    if cfg!(windows) {
        a.eq_ignore_ascii_case(b)
    } else {
        a == b
    }
}

/// Move `path` to the front, without duplicates, capped at [`MAX_RECENT`].
pub fn push(list: &mut Vec<String>, path: &str) {
    list.retain(|p| !same_path(p, path));
    list.insert(0, path.to_string());
    list.truncate(MAX_RECENT);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_dedupes_and_caps() {
        let mut list = Vec::new();
        for i in 0..15 {
            push(&mut list, &format!("db{i}.sqlite"));
        }
        push(&mut list, "db10.sqlite");
        assert_eq!(list.len(), MAX_RECENT);
        assert_eq!(list[0], "db10.sqlite");
        assert_eq!(list.iter().filter(|p| *p == "db10.sqlite").count(), 1);
    }

    #[test]
    fn save_and_load_roundtrip_drops_missing() -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("dbcraft-recent-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let real = dir.join("real.sqlite");
        std::fs::write(&real, b"")?;
        let file = dir.join("recent.json");
        let real_s = real.to_string_lossy().to_string();
        save_to(
            &file,
            &[
                real_s.clone(),
                dir.join("gone.sqlite").to_string_lossy().to_string(),
            ],
        )?;
        assert_eq!(load_from(&file), vec![real_s]);
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }
}
