//! Who may use the live control channel. The window writes a new random token to a file in
//! the user's own settings folder; a client must send it as its first line. A web page can
//! reach the port but cannot read the file, and its HTTP request line is not a token.

use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Where the window on `port` keeps its token.
pub fn token_file(port: u16) -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    };
    base.map(|b| {
        b.join("DatabaseCraft")
            .join(format!("control-{port}.token"))
    })
}

/// Write the token to a new file that only this user can read.
pub fn save_token(file: &Path, token: &str) -> std::io::Result<()> {
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    match std::fs::remove_file(file) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(file)?.write_all(token.as_bytes())
}

/// The first line a client sends.
pub fn hello(token: &str) -> String {
    json!({ "method": "auth", "token": token }).to_string()
}

/// Whether a client's first line carries the right token.
pub fn accepts(first_line: &str, token: &str) -> bool {
    let Ok(msg) = serde_json::from_str::<Value>(first_line) else {
        return false;
    };
    let given = msg["token"].as_str().unwrap_or("").as_bytes();
    let wanted = token.as_bytes();
    // Compare every byte, so the time taken says nothing about the token.
    let differences = given.iter().zip(wanted).fold(0, |d, (a, b)| d | (a ^ b));
    msg["method"] == "auth" && !wanted.is_empty() && given.len() == wanted.len() && differences == 0
}
