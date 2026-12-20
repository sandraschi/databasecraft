//! PostgreSQL backend for `DatabaseStore` (also used for Doltgres, which speaks the
//! Postgres wire protocol).
//!
//! The blocking `postgres` client drives its own small runtime and must not be called
//! from inside a tokio runtime, which is exactly where DatabaseCraft's dispatch runs.
//! So the client lives on a dedicated worker thread and the store sends it jobs.
//!
//! Values travel as text with explicit casts to the parameter's real type, and query
//! results are typed from the prepared statement but fetched over the text protocol,
//! so every column type can be displayed (not only the ones with a Rust mapping).
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]

use crate::{ColumnInfo, ForeignKeyInfo, QueryResult, StoreError, TableSchema};
use postgres::types::{ToSql, Type};
use postgres::{Client, NoTls, SimpleQueryMessage};
use std::sync::{mpsc, Mutex};

type Job = Box<dyn FnOnce(&mut Client) + Send>;

pub struct PgBackend {
    tx: Mutex<mpsc::Sender<Job>>,
    /// Connection description without the password, for display.
    pub label: String,
}

pub(crate) fn pg_err(e: postgres::Error) -> StoreError {
    match e.as_db_error() {
        Some(db) => StoreError::Postgres(format!("{} ({})", db.message(), db.code().code())),
        None => StoreError::Postgres(e.to_string()),
    }
}

/// Remove the password from a `postgres://` URL or a `key=value` connection string.
pub fn redact(conn: &str) -> String {
    if let Some(scheme_end) = conn.find("://") {
        let rest = &conn[scheme_end + 3..];
        let authority_end = rest.find('/').unwrap_or(rest.len());
        let authority = &rest[..authority_end];
        if let Some(at) = authority.rfind('@') {
            let userinfo = &authority[..at];
            let user = userinfo.split(':').next().unwrap_or("");
            return format!("{}{}@{}", &conn[..scheme_end + 3], user, &rest[at + 1..]);
        }
        return conn.to_string();
    }
    conn.split_whitespace()
        .filter(|kv| !kv.to_ascii_lowercase().starts_with("password="))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Rewrite `?N` / `$N` placeholders outside string literals and quoted identifiers.
/// `f(n)` returns the replacement text for placeholder number `n`.
pub(crate) fn map_placeholders(sql: &str, marker: char, f: impl Fn(usize) -> String) -> String {
    let chars: Vec<char> = sql.chars().collect();
    let mut out = String::with_capacity(sql.len() + 16);
    let mut i = 0;
    let mut in_single = false;
    let mut in_double = false;
    while i < chars.len() {
        let c = chars[i];
        if in_single {
            out.push(c);
            if c == '\'' {
                in_single = false;
            }
            i += 1;
            continue;
        }
        if in_double {
            out.push(c);
            if c == '"' {
                in_double = false;
            }
            i += 1;
            continue;
        }
        match c {
            '\'' => {
                in_single = true;
                out.push(c);
                i += 1;
            }
            '"' => {
                in_double = true;
                out.push(c);
                i += 1;
            }
            _ if c == marker && i + 1 < chars.len() && chars[i + 1].is_ascii_digit() => {
                let mut j = i + 1;
                while j < chars.len() && chars[j].is_ascii_digit() {
                    j += 1;
                }
                let digits: String = chars[i + 1..j].iter().collect();
                match digits.parse::<usize>() {
                    Ok(n) => out.push_str(&f(n)),
                    Err(_) => out.push_str(&chars[i..j].iter().collect::<String>()),
                }
                i = j;
            }
            _ => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

fn is_text_type(t: &Type) -> bool {
    matches!(
        *t,
        Type::TEXT | Type::VARCHAR | Type::BPCHAR | Type::NAME | Type::UNKNOWN
    )
}

fn quote_ident(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

/// JSON value as the text Postgres will cast from.
fn json_to_text(v: &serde_json::Value) -> Option<String> {
    match v {
        serde_json::Value::Null => None,
        serde_json::Value::Bool(b) => Some(if *b { "true" } else { "false" }.to_string()),
        serde_json::Value::Number(n) => Some(n.to_string()),
        serde_json::Value::String(s) => Some(s.clone()),
        other => Some(other.to_string()),
    }
}

/// Text-protocol value to JSON, using the column type from the prepared statement.
fn text_to_json(text: Option<&str>, ty: &Type) -> serde_json::Value {
    let Some(s) = text else {
        return serde_json::Value::Null;
    };
    match *ty {
        Type::INT2 | Type::INT4 | Type::INT8 | Type::OID => s
            .parse::<i64>()
            .map(|n| serde_json::Value::Number(n.into()))
            .unwrap_or_else(|_| serde_json::Value::String(s.to_string())),
        Type::FLOAT4 | Type::FLOAT8 | Type::NUMERIC => s
            .parse::<f64>()
            .ok()
            .and_then(serde_json::Number::from_f64)
            .map(serde_json::Value::Number)
            .unwrap_or_else(|| serde_json::Value::String(s.to_string())),
        Type::BOOL => serde_json::Value::Bool(s == "t" || s == "true"),
        _ => serde_json::Value::String(s.to_string()),
    }
}

/// Read-only classification for a single statement (Postgres has no `readonly()` flag).
pub(crate) fn looks_read_only(sql: &str) -> bool {
    let lower = sql.trim_start().to_ascii_lowercase();
    let first = lower.split_whitespace().next().unwrap_or("");
    let read_verbs = ["select", "values", "show", "explain", "table"];
    if read_verbs.contains(&first) {
        return true;
    }
    if first == "with" {
        // Data-modifying CTEs make it a write.
        let words: Vec<&str> = lower
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .collect();
        return !words
            .iter()
            .any(|w| matches!(*w, "insert" | "update" | "delete" | "merge"));
    }
    false
}

impl PgBackend {
    /// Connect (plain TCP, no TLS) on a dedicated worker thread.
    pub fn connect(conn_str: &str) -> Result<Self, StoreError> {
        let (tx, rx) = mpsc::channel::<Job>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
        let owned = conn_str.to_string();
        std::thread::Builder::new()
            .name("databasecraft-pg".to_string())
            .spawn(move || {
                let mut client = match Client::connect(&owned, NoTls) {
                    Ok(c) => {
                        let _ = ready_tx.send(Ok(()));
                        c
                    }
                    Err(e) => {
                        let msg = match pg_err(e) {
                            StoreError::Postgres(m) => m,
                            other => other.to_string(),
                        };
                        let _ = ready_tx.send(Err(msg));
                        return;
                    }
                };
                while let Ok(job) = rx.recv() {
                    job(&mut client);
                }
            })
            .map_err(|e| StoreError::Postgres(format!("could not start worker thread: {e}")))?;
        ready_rx
            .recv()
            .map_err(|_| StoreError::Postgres("postgres worker exited during connect".to_string()))?
            .map_err(|e| StoreError::Postgres(format!("connect failed: {e}")))?;
        Ok(Self {
            tx: Mutex::new(tx),
            label: redact(conn_str),
        })
    }

    fn run<R: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Client) -> Result<R, StoreError> + Send + 'static,
    ) -> Result<R, StoreError> {
        let (rtx, rrx) = mpsc::channel();
        let job: Job = Box::new(move |c| {
            let _ = rtx.send(f(c));
        });
        self.tx
            .lock()
            .map_err(|e| StoreError::Lock(e.to_string()))?
            .send(job)
            .map_err(|_| StoreError::Postgres("connection closed".to_string()))?;
        rrx.recv()
            .map_err(|_| StoreError::Postgres("worker stopped without an answer".to_string()))?
    }

    pub fn query(&self, sql: &str) -> Result<QueryResult, StoreError> {
        let sql = sql.to_string();
        self.run(move |c| {
            // Prepare first: gives column types and rejects multiple statements.
            let stmt = c.prepare(&sql).map_err(pg_err)?;
            if !stmt.params().is_empty() {
                return Err(StoreError::InvalidInput(
                    "query has parameters; use execute_params".to_string(),
                ));
            }
            let types: Vec<Type> = stmt
                .columns()
                .iter()
                .map(|col| col.type_().clone())
                .collect();
            let columns: Vec<String> = stmt
                .columns()
                .iter()
                .map(|col| col.name().to_string())
                .collect();
            let mut rows = Vec::new();
            for msg in c.simple_query(&sql).map_err(pg_err)? {
                if let SimpleQueryMessage::Row(r) = msg {
                    let mut row = Vec::with_capacity(r.len());
                    for i in 0..r.len() {
                        let ty = types.get(i).unwrap_or(&Type::TEXT);
                        row.push(text_to_json(r.get(i), ty));
                    }
                    rows.push(row);
                }
            }
            let row_count = rows.len();
            Ok(QueryResult {
                columns,
                rows,
                row_count,
            })
        })
    }

    /// Run SQL without parameters. One statement reports rows changed; a script runs as a batch.
    pub fn execute(&self, sql: &str) -> Result<usize, StoreError> {
        let sql = sql.to_string();
        self.run(move |c| match c.execute(sql.as_str(), &[]) {
            Ok(n) => Ok(n as usize),
            Err(e) => {
                let multi = e
                    .as_db_error()
                    .map(|d| d.message().contains("multiple commands"))
                    .unwrap_or(false);
                if multi {
                    c.batch_execute(&sql).map_err(pg_err)?;
                    Ok(0)
                } else {
                    Err(pg_err(e))
                }
            }
        })
    }

    /// All-or-nothing: BEGIN, every statement, COMMIT, in one job on the worker's
    /// connection, so nothing else runs in between. ROLLBACK on the first failure.
    pub fn transaction(
        &self,
        statements: &[(String, Vec<serde_json::Value>)],
    ) -> Result<Vec<usize>, (usize, StoreError)> {
        let statements = statements.to_vec();
        let n = statements.len();
        self.run(move |c| {
            c.batch_execute("BEGIN").map_err(pg_err)?;
            let mut counts = Vec::with_capacity(n);
            for (i, (sql, params)) in statements.iter().enumerate() {
                match Self::execute_params_inner(c, sql, params) {
                    Ok(k) => counts.push(k as usize),
                    Err(e) => {
                        let _ = c.batch_execute("ROLLBACK");
                        return Ok(Err((i, e)));
                    }
                }
            }
            if let Err(e) = c.batch_execute("COMMIT") {
                let _ = c.batch_execute("ROLLBACK");
                return Ok(Err((n, pg_err(e))));
            }
            Ok(Ok(counts))
        })
        .unwrap_or_else(|e| Err((0, e)))
    }

    fn execute_params_inner(
        c: &mut Client,
        sql: &str,
        params: &[serde_json::Value],
    ) -> Result<u64, StoreError> {
        let (stmt, texts) = Self::prepare_cast(c, sql, params)?;
        let refs: Vec<&(dyn ToSql + Sync)> =
            texts.iter().map(|t| t as &(dyn ToSql + Sync)).collect();
        c.execute(&stmt, &refs).map_err(pg_err)
    }

    /// Prepare `sql` with every parameter sent as text and cast to its real type.
    fn prepare_cast(
        c: &mut Client,
        sql: &str,
        params: &[serde_json::Value],
    ) -> Result<(postgres::Statement, Vec<Option<String>>), StoreError> {
        let sql = map_placeholders(sql, '?', |n| format!("${n}"));
        let probe = c.prepare(&sql).map_err(pg_err)?;
        if probe.params().len() != params.len() {
            return Err(StoreError::InvalidInput(format!(
                "statement has {} parameters, {} values given",
                probe.params().len(),
                params.len()
            )));
        }
        // Send every value as text and cast it to the parameter's real type, so no
        // Rust type mapping is needed for numeric, dates, uuid, enums, arrays, ...
        let types = probe.params().to_vec();
        let cast_sql = map_placeholders(&sql, '$', |n| match types.get(n.wrapping_sub(1)) {
            Some(t) if !is_text_type(t) => format!(
                "(${n}::text)::{}.{}",
                quote_ident(t.schema()),
                quote_ident(t.name())
            ),
            _ => format!("${n}"),
        });
        let stmt = c
            .prepare_typed(&cast_sql, &vec![Type::TEXT; params.len()])
            .map_err(pg_err)?;
        let texts: Vec<Option<String>> = params.iter().map(json_to_text).collect();
        Ok((stmt, texts))
    }

    /// One SELECT with bound values. Each row comes back as `row_to_json` text, so every
    /// Postgres type arrives as JSON without a per-type Rust mapping.
    pub fn query_params(
        &self,
        sql: &str,
        params: &[serde_json::Value],
    ) -> Result<QueryResult, StoreError> {
        let inner = sql.trim().trim_end_matches(';').to_string();
        let params = params.to_vec();
        self.run(move |c| {
            let pg_inner = map_placeholders(&inner, '?', |n| format!("${n}"));
            let columns: Vec<String> = c
                .prepare(&pg_inner)
                .map_err(pg_err)?
                .columns()
                .iter()
                .map(|col| col.name().to_string())
                .collect();
            let wrapped = format!("SELECT row_to_json(q)::text FROM ({inner}) AS q");
            let (stmt, texts) = Self::prepare_cast(c, &wrapped, &params)?;
            let refs: Vec<&(dyn ToSql + Sync)> =
                texts.iter().map(|t| t as &(dyn ToSql + Sync)).collect();
            let mut rows = Vec::new();
            for r in c.query(&stmt, &refs).map_err(pg_err)? {
                let text: String = r.try_get(0).map_err(pg_err)?;
                let obj: serde_json::Value = serde_json::from_str(&text)
                    .map_err(|e| StoreError::Postgres(format!("row_to_json: {e}")))?;
                rows.push(columns.iter().map(|k| obj[k].clone()).collect());
            }
            let row_count = rows.len();
            Ok(QueryResult {
                columns,
                rows,
                row_count,
            })
        })
    }

    pub fn execute_params(
        &self,
        sql: &str,
        params: &[serde_json::Value],
    ) -> Result<usize, StoreError> {
        let sql = sql.to_string();
        let params = params.to_vec();
        self.run(move |c| Self::execute_params_inner(c, &sql, &params).map(|n| n as usize))
    }

    /// Insert and report the new row's id: with `pk_col`, via `RETURNING "pk"` (works on
    /// Postgres and Doltgres); otherwise via `lastval()` (Postgres only, needs a sequence).
    /// `None` when neither applies or the key is not an integer.
    pub fn insert_params(
        &self,
        sql: &str,
        params: &[serde_json::Value],
        pk_col: Option<&str>,
    ) -> Result<(usize, Option<i64>), StoreError> {
        let sql = sql.trim().trim_end_matches(';').to_string();
        let params = params.to_vec();
        let pk_col = pk_col.map(str::to_string);
        self.run(move |c| {
            if let Some(pk) = pk_col {
                if !sql.to_ascii_lowercase().contains(" returning ") {
                    let returning = format!("{sql} RETURNING {}", quote_ident(&pk));
                    let (stmt, texts) = Self::prepare_cast(c, &returning, &params)?;
                    let refs: Vec<&(dyn ToSql + Sync)> =
                        texts.iter().map(|t| t as &(dyn ToSql + Sync)).collect();
                    let rows = c.query(&stmt, &refs).map_err(pg_err)?;
                    let id = rows.first().and_then(|r| {
                        r.try_get::<_, i64>(0)
                            .ok()
                            .or_else(|| r.try_get::<_, i32>(0).ok().map(i64::from))
                            .or_else(|| r.try_get::<_, i16>(0).ok().map(i64::from))
                    });
                    return Ok((rows.len(), id));
                }
            }
            let n = Self::execute_params_inner(c, &sql, &params)?;
            let id = c
                .query_one("SELECT lastval()", &[])
                .ok()
                .and_then(|row| row.try_get::<_, i64>(0).ok());
            Ok((n as usize, id))
        })
    }

    /// Compile without running. Read-only is decided from the statement text.
    pub fn check_statement(&self, sql: &str) -> Result<bool, StoreError> {
        let sql = map_placeholders(sql, '?', |n| format!("${n}"));
        self.run(move |c| {
            c.prepare(&sql).map_err(pg_err)?;
            Ok(looks_read_only(&sql))
        })
    }

    pub fn list_tables(&self) -> Result<Vec<String>, StoreError> {
        self.run(|c| {
            let rows = c
                .query(
                    "SELECT table_name::text FROM information_schema.tables \
                     WHERE table_schema = current_schema() AND table_type = 'BASE TABLE' \
                     ORDER BY 1",
                    &[],
                )
                .map_err(pg_err)?;
            Ok(rows
                .iter()
                .filter_map(|r| r.try_get::<_, String>(0).ok())
                .collect())
        })
    }

    pub fn table_schema(&self, table: &str) -> Result<TableSchema, StoreError> {
        let table = table.to_string();
        self.run(move |c| {
            let cols = c
                .query(
                    "SELECT ordinal_position::int8, column_name::text, data_type::text, \
                            is_nullable::text, column_default::text \
                     FROM information_schema.columns \
                     WHERE table_schema = current_schema() AND table_name = $1::text \
                     ORDER BY ordinal_position",
                    &[&table],
                )
                .map_err(pg_err)?;
            if cols.is_empty() {
                return Err(StoreError::NotFound(format!("table '{table}' not found")));
            }
            let pk_rows = c
                .query(
                    "SELECT kcu.column_name::text \
                     FROM information_schema.table_constraints tc \
                     JOIN information_schema.key_column_usage kcu \
                       ON tc.constraint_name = kcu.constraint_name \
                      AND tc.table_schema = kcu.table_schema \
                      AND tc.table_name = kcu.table_name \
                     WHERE tc.constraint_type = 'PRIMARY KEY' \
                       AND tc.table_schema = current_schema() AND tc.table_name = $1::text",
                    &[&table],
                )
                .map_err(pg_err)?;
            let pks: Vec<String> = pk_rows
                .iter()
                .filter_map(|r| r.try_get::<_, String>(0).ok())
                .collect();
            let columns = cols
                .iter()
                .map(|r| {
                    let name: String = r.try_get(1).unwrap_or_default();
                    ColumnInfo {
                        cid: r.try_get::<_, i64>(0).unwrap_or(0) - 1,
                        pk: pks.contains(&name),
                        name,
                        data_type: r.try_get::<_, String>(2).unwrap_or_default().to_uppercase(),
                        notnull: r
                            .try_get::<_, String>(3)
                            .map(|s| s == "NO")
                            .unwrap_or(false),
                        dflt_value: r.try_get::<_, Option<String>>(4).unwrap_or(None),
                    }
                })
                .collect();
            let foreign_keys = Self::foreign_keys(c, &table).unwrap_or_default();
            Ok(TableSchema {
                name: table.clone(),
                columns,
                foreign_keys,
            })
        })
    }

    fn foreign_keys(c: &mut Client, table: &str) -> Result<Vec<ForeignKeyInfo>, StoreError> {
        // Pair FK columns with referenced columns by position (works for composite keys).
        let rows = c
            .query(
                "SELECT kcu.column_name::text, ref.table_name::text, ref.column_name::text \
                 FROM information_schema.referential_constraints rc \
                 JOIN information_schema.key_column_usage kcu \
                   ON kcu.constraint_name = rc.constraint_name \
                  AND kcu.constraint_schema = rc.constraint_schema \
                 JOIN information_schema.key_column_usage ref \
                   ON ref.constraint_name = rc.unique_constraint_name \
                  AND ref.constraint_schema = rc.unique_constraint_schema \
                  AND ref.ordinal_position = kcu.position_in_unique_constraint \
                 WHERE kcu.table_schema = current_schema() AND kcu.table_name = $1::text \
                 ORDER BY rc.constraint_name, kcu.ordinal_position",
                &[&table],
            )
            .map_err(pg_err)?;
        Ok(rows
            .iter()
            .enumerate()
            .map(|(i, r)| ForeignKeyInfo {
                id: i as i64,
                seq: 0,
                from: r.try_get(0).unwrap_or_default(),
                table: r.try_get(1).unwrap_or_default(),
                to: r.try_get(2).unwrap_or_default(),
            })
            .collect())
    }

    /// Server version and, for Dolt-family servers, the Dolt version.
    pub fn engine_info(&self) -> Result<(String, Option<String>), StoreError> {
        self.run(|c| {
            let version: String = c
                .query_one("SELECT version()", &[])
                .map_err(pg_err)?
                .try_get(0)
                .unwrap_or_default();
            let dolt = c
                .query_one("SELECT dolt_version()::text", &[])
                .ok()
                .and_then(|r| r.try_get::<_, String>(0).ok());
            Ok((version, dolt))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_skip_literals_and_identifiers() {
        let sql = "UPDATE \"a?1\" SET x = ?1, note = 'what?2' WHERE id = ?2";
        assert_eq!(
            map_placeholders(sql, '?', |n| format!("${n}")),
            "UPDATE \"a?1\" SET x = $1, note = 'what?2' WHERE id = $2"
        );
    }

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
    }

    #[test]
    fn read_only_classification() {
        assert!(looks_read_only("  SELECT 1"));
        assert!(looks_read_only("WITH t AS (SELECT 1) SELECT * FROM t"));
        assert!(!looks_read_only(
            "WITH d AS (DELETE FROM t RETURNING *) SELECT * FROM d"
        ));
        assert!(!looks_read_only("UPDATE t SET x = 1"));
    }

    #[test]
    fn text_values_get_json_types() {
        assert_eq!(text_to_json(Some("42"), &Type::INT4), serde_json::json!(42));
        assert_eq!(
            text_to_json(Some("1.5"), &Type::NUMERIC),
            serde_json::json!(1.5)
        );
        assert_eq!(
            text_to_json(Some("t"), &Type::BOOL),
            serde_json::json!(true)
        );
        assert_eq!(text_to_json(None, &Type::TEXT), serde_json::Value::Null);
        assert_eq!(
            text_to_json(Some("2026-12-09"), &Type::DATE),
            serde_json::json!("2026-12-09")
        );
    }
}
