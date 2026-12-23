//! PostgreSQL connection strings: hiding the password, and the TLS settings.
//!
//! `sslmode` follows libpq: `disable`, `prefer` (default: encrypt if the server offers it),
//! `require` (always encrypt, certificate not checked), `verify-ca` and `verify-full`
//! (certificate checked, `verify-full` also the host name). `sslrootcert` names a PEM file
//! with an extra trusted CA. The `postgres` crate knows only the first three modes and no
//! `sslrootcert`, so both settings are taken out of the string here.
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]

use crate::StoreError;
use postgres::config::SslMode;
use postgres::Config;
use postgres_native_tls::MakeTlsConnector;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TlsMode {
    Disable,
    Prefer,
    Require,
    VerifyCa,
    VerifyFull,
}

/// Split `key=value` pairs; values may be `'quoted'`, and `\` escapes the next character.
/// `None` when the text is not well formed.
fn parse_pairs(conn: &str) -> Option<Vec<(String, String)>> {
    let mut chars = conn.chars().peekable();
    let mut pairs = Vec::new();
    loop {
        while chars.next_if(|c| c.is_whitespace()).is_some() {}
        if chars.peek().is_none() {
            return Some(pairs);
        }
        let mut key = String::new();
        while let Some(c) = chars.next_if(|c| *c != '=' && !c.is_whitespace()) {
            key.push(c);
        }
        while chars.next_if(|c| c.is_whitespace()).is_some() {}
        if key.is_empty() || chars.next() != Some('=') {
            return None;
        }
        while chars.next_if(|c| c.is_whitespace()).is_some() {}
        let quoted = chars.next_if_eq(&'\'').is_some();
        let mut value = String::new();
        loop {
            match chars.next() {
                None if quoted => return None,
                None => break,
                Some('\'') if quoted => break,
                Some(c) if !quoted && c.is_whitespace() => break,
                Some('\\') => value.push(chars.next()?),
                Some(c) => value.push(c),
            }
        }
        pairs.push((key, value));
    }
}

fn join_pairs(pairs: &[(String, String)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| {
            if v.is_empty() || v.contains(|c: char| c.is_whitespace() || c == '\'' || c == '\\') {
                let escaped = v.replace('\\', "\\\\").replace('\'', "\\'");
                format!("{k}='{escaped}'")
            } else {
                format!("{k}={v}")
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Take the `?key=value&...` pairs for which `take` is true out of a URL.
fn split_url_query(url: &str, take: impl Fn(&str) -> bool) -> (String, Vec<(String, String)>) {
    let Some((base, query)) = url.split_once('?') else {
        return (url.to_string(), Vec::new());
    };
    let mut taken = Vec::new();
    let mut kept = Vec::new();
    for part in query.split('&') {
        let (k, v) = part.split_once('=').unwrap_or((part, ""));
        if take(k) {
            taken.push((k.to_string(), percent_decode(v)));
        } else {
            kept.push(part);
        }
    }
    let rest = if kept.is_empty() {
        base.to_string()
    } else {
        format!("{base}?{}", kept.join("&"))
    };
    (rest, taken)
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(b) if bytes[i] == b'%' => {
                out.push(b);
                i += 3;
            }
            _ => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Remove the password from a `postgres://` URL or a `key=value` connection string.
pub fn redact(conn: &str) -> String {
    let secret = |k: &str| k.eq_ignore_ascii_case("password");
    if let Some(scheme_end) = conn.find("://") {
        let (conn, _) = split_url_query(conn, secret);
        let rest = &conn[scheme_end + 3..];
        let authority_end = rest.find('/').unwrap_or(rest.len());
        let authority = &rest[..authority_end];
        if let Some(at) = authority.rfind('@') {
            let userinfo = &authority[..at];
            let user = userinfo.split(':').next().unwrap_or("");
            return format!("{}{}@{}", &conn[..scheme_end + 3], user, &rest[at + 1..]);
        }
        return conn;
    }
    match parse_pairs(conn) {
        Some(mut pairs) => {
            pairs.retain(|(k, _)| !secret(k));
            join_pairs(&pairs)
        }
        // Not parseable, so there is no telling where a password ends: show nothing of it.
        None => "(unreadable connection string)".to_string(),
    }
}

/// A connection string ready to use: server settings plus the TLS connector.
pub(crate) struct PgConnect {
    pub config: Config,
    pub connector: MakeTlsConnector,
    /// The connection cannot succeed without encryption.
    pub always_encrypted: bool,
}

pub(crate) fn prepare(conn: &str) -> Result<PgConnect, StoreError> {
    let is_tls = |k: &str| k == "sslmode" || k == "sslrootcert";
    let (rest, settings) = if conn.contains("://") {
        split_url_query(conn, is_tls)
    } else {
        let pairs = parse_pairs(conn).ok_or_else(|| {
            StoreError::Postgres("connection string is not valid key=value text".to_string())
        })?;
        let (tls, other): (Vec<_>, Vec<_>) = pairs.into_iter().partition(|(k, _)| is_tls(k));
        (join_pairs(&other), tls)
    };
    let mut mode = TlsMode::Prefer;
    let mut root = None;
    for (key, value) in settings {
        if key == "sslrootcert" {
            root = Some(value).filter(|v| !v.is_empty());
            continue;
        }
        mode = match value.as_str() {
            "disable" => TlsMode::Disable,
            "allow" | "prefer" | "" => TlsMode::Prefer,
            "require" => TlsMode::Require,
            "verify-ca" => TlsMode::VerifyCa,
            "verify-full" => TlsMode::VerifyFull,
            other => {
                return Err(StoreError::Postgres(format!(
                    "unknown sslmode '{other}' (use disable, prefer, require, verify-ca or verify-full)"
                )))
            }
        };
    }
    // As in libpq: naming a CA with `require` means it has to be the one that signed.
    if mode == TlsMode::Require && root.is_some() {
        mode = TlsMode::VerifyCa;
    }

    let tls_err = |e: native_tls::Error| StoreError::Postgres(format!("TLS setup failed: {e}"));
    let mut tls = native_tls::TlsConnector::builder();
    tls.danger_accept_invalid_certs(!matches!(mode, TlsMode::VerifyCa | TlsMode::VerifyFull));
    tls.danger_accept_invalid_hostnames(mode != TlsMode::VerifyFull);
    if let Some(path) = root {
        let bad = |e: String| StoreError::Postgres(format!("CA certificate {path}: {e}"));
        let pem = std::fs::read(&path).map_err(|e| bad(e.to_string()))?;
        let cert = native_tls::Certificate::from_pem(&pem).map_err(|e| bad(e.to_string()))?;
        tls.add_root_certificate(cert);
    }
    let mut config: Config = rest.parse().map_err(crate::pg::pg_err)?;
    config.ssl_mode(match mode {
        TlsMode::Disable => SslMode::Disable,
        TlsMode::Prefer => SslMode::Prefer,
        _ => SslMode::Require,
    });
    Ok(PgConnect {
        config,
        connector: MakeTlsConnector::new(tls.build().map_err(tls_err)?),
        always_encrypted: !matches!(mode, TlsMode::Disable | TlsMode::Prefer),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redact_hides_passwords() {
        assert_eq!(
            redact("postgres://admin:secret@localhost:5432/shop"),
            "postgres://admin@localhost:5432/shop"
        );
        assert_eq!(
            redact("host=db user=admin password=secret dbname=shop"),
            "host=db user=admin dbname=shop"
        );
        // Spaces and escaped quotes inside a quoted password.
        assert_eq!(
            redact(r"host='db' password='my \' secret word' dbname=shop"),
            "host=db dbname=shop"
        );
        assert_eq!(
            redact("postgres://admin@db/shop?password=secret&connect_timeout=2"),
            "postgres://admin@db/shop?connect_timeout=2"
        );
        assert!(!redact("host=db password='secret").contains("secret"));
    }

    #[test]
    fn pairs_survive_a_round_trip() {
        let text = r"host=db password='a \' b\\c' dbname='' user=x";
        let pairs = parse_pairs(text).unwrap_or_default();
        assert_eq!(pairs.len(), 4);
        assert_eq!(pairs[1].1, r"a ' b\c");
        assert_eq!(parse_pairs(&join_pairs(&pairs)), Some(pairs));
    }

    #[test]
    fn tls_settings_are_taken_out_of_the_url() {
        let (rest, taken) = split_url_query(
            "postgres://u@h/db?sslmode=verify-full&connect_timeout=2&sslrootcert=C%3A%5Cca%20x.pem",
            |k| k.starts_with("ssl"),
        );
        assert_eq!(rest, "postgres://u@h/db?connect_timeout=2");
        assert_eq!(taken[1].1, r"C:\ca x.pem");
    }

    #[test]
    fn only_require_and_up_promise_encryption() -> Result<(), StoreError> {
        for (mode, always) in [
            ("disable", false),
            ("prefer", false),
            ("require", true),
            ("verify-full", true),
        ] {
            let p = prepare(&format!("host=h user=u sslmode={mode}"))?;
            assert_eq!(p.always_encrypted, always, "{mode}");
        }
        Ok(())
    }
}
