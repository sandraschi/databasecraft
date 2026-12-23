//! L1 DatabaseCraft Store: SQLite & local-first relational storage engine.
//!
//! Enforces zero-panic, zero-unwrap containment over rusqlite.
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::unimplemented)]
#![deny(clippy::todo)]

pub mod access_import;
mod access_links;
mod access_schema;
// The PostgreSQL backend needs sockets and threads, so wasm32 (browser) builds get a stub
// with the same surface whose `connect` always returns `StoreError::Unsupported`.
#[cfg(not(target_arch = "wasm32"))]
pub mod pg;
#[cfg(target_arch = "wasm32")]
#[path = "pg_wasm.rs"]
pub mod pg;
#[cfg(not(target_arch = "wasm32"))]
mod pg_conn;
pub mod vector;

pub use vector::{
    cosine_similarity, dot_product, generate_text_embedding, l2_distance, pack_vector,
    unpack_vector, FtsMatch, HybridMatch, VectorMatch, VectorMetric,
};

use rusqlite::{types::ValueRef, Connection};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

#[derive(Debug)]
pub enum StoreError {
    Sqlite(String),
    Postgres(String),
    Lock(String),
    InvalidInput(String),
    NotFound(String),
    /// The feature exists only for SQLite / `.dbcraft` files.
    Unsupported(String),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::Sqlite(msg) => write!(f, "sqlite error: {msg}"),
            StoreError::Postgres(msg) => write!(f, "postgres error: {msg}"),
            StoreError::Lock(msg) => write!(f, "store lock poisoned: {msg}"),
            StoreError::InvalidInput(msg) => write!(f, "invalid input: {msg}"),
            StoreError::NotFound(msg) => write!(f, "not found: {msg}"),
            StoreError::Unsupported(msg) => write!(f, "not supported: {msg}"),
        }
    }
}

/// SQL dialect of the open database, for code that generates SQL (canvas, NLQ).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SqlDialect {
    Sqlite,
    Postgres,
}

enum Backend {
    Sqlite(Mutex<Connection>),
    Postgres(pg::PgBackend),
}

impl std::error::Error for StoreError {}

impl From<rusqlite::Error> for StoreError {
    fn from(err: rusqlite::Error) -> Self {
        StoreError::Sqlite(err.to_string())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ColumnInfo {
    pub cid: i64,
    pub name: String,
    pub data_type: String,
    pub notnull: bool,
    pub dflt_value: Option<String>,
    pub pk: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ForeignKeyInfo {
    pub id: i64,
    pub seq: i64,
    pub table: String,
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TableSchema {
    pub name: String,
    pub columns: Vec<ColumnInfo>,
    pub foreign_keys: Vec<ForeignKeyInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FullSchema {
    pub tables: Vec<TableSchema>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct QueryResult {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<serde_json::Value>>,
    pub row_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ColumnProfile {
    pub name: String,
    pub data_type: String,
    pub null_count: usize,
    pub distinct_count: usize,
    pub min_value: Option<String>,
    pub max_value: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TableProfile {
    pub table: String,
    pub total_rows: usize,
    pub columns: Vec<ColumnProfile>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FkViolation {
    pub table: String,
    pub rowid: i64,
    pub target_table: String,
    pub fkid: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DiagnosticReport {
    pub is_healthy: bool,
    pub integrity_ok: bool,
    pub integrity_errors: Vec<String>,
    pub fk_violations: Vec<FkViolation>,
    pub total_tables: usize,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RepairReport {
    pub action_taken: String,
    pub indexes_rebuilt: bool,
    pub orphans_purged: usize,
    pub vacuum_succeeded: bool,
    pub salvage_path: Option<String>,
    pub final_health_status: String,
}

pub struct DatabaseStore {
    backend: Backend,
}

impl DatabaseStore {
    /// Connect to a PostgreSQL-compatible server (Postgres, Doltgres).
    /// Accepts `postgres://user:pass@host:port/db` or `host=.. user=.. dbname=..`.
    /// `sslmode` (default `prefer`) and `sslrootcert` work as in libpq, including `verify-full`.
    pub fn connect_postgres(conn_str: &str) -> Result<Self, StoreError> {
        Ok(Self {
            backend: Backend::Postgres(pg::PgBackend::connect(conn_str)?),
        })
    }

    pub fn dialect(&self) -> SqlDialect {
        match self.backend {
            Backend::Sqlite(_) => SqlDialect::Sqlite,
            Backend::Postgres(_) => SqlDialect::Postgres,
        }
    }

    /// Engine name, server version and (for Dolt-family servers) the Dolt version.
    pub fn engine_info(&self) -> Result<serde_json::Value, StoreError> {
        match &self.backend {
            Backend::Sqlite(_) => {
                let v = self.query("SELECT sqlite_version();")?;
                Ok(serde_json::json!({
                    "engine": "sqlite",
                    "server_version": v.rows.first().and_then(|r| r.first()).cloned(),
                    "dolt_version": null,
                }))
            }
            Backend::Postgres(p) => {
                let (version, dolt, tls) = p.engine_info()?;
                Ok(serde_json::json!({
                    "engine": if dolt.is_some() { "doltgres" } else { "postgres" },
                    "server_version": version,
                    "dolt_version": dolt,
                    "connection": p.label,
                    "tls": tls,
                }))
            }
        }
    }

    /// The SQLite connection, or `Unsupported` on a server backend. All SQLite-only
    /// features (vectors, FTS5, salvage, VACUUM, PRAGMA diagnostics) go through here.
    fn sqlite(&self) -> Result<MutexGuard<'_, Connection>, StoreError> {
        match &self.backend {
            Backend::Sqlite(m) => m.lock().map_err(|e| StoreError::Lock(e.to_string())),
            Backend::Postgres(_) => Err(StoreError::Unsupported(
                "this feature is only available for SQLite / .dbcraft databases".to_string(),
            )),
        }
    }

    /// Refuse SQLite-only features on a server backend before they touch the server
    /// (some of them go through `execute`/`query`, which would otherwise route there).
    fn sqlite_only(&self, feature: &str) -> Result<(), StoreError> {
        match &self.backend {
            Backend::Sqlite(_) => Ok(()),
            Backend::Postgres(_) => Err(StoreError::Unsupported(format!(
                "{feature} is only available for SQLite / .dbcraft databases"
            ))),
        }
    }

    fn postgres(&self) -> Option<&pg::PgBackend> {
        match &self.backend {
            Backend::Postgres(p) => Some(p),
            Backend::Sqlite(_) => None,
        }
    }

    /// Open an in-memory SQLite database.
    pub fn open_in_memory() -> Result<Self, StoreError> {
        let conn = Connection::open_in_memory()?;
        // Enable WAL-equivalent pragmas for integrity
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;",
        )?;
        Ok(Self {
            backend: Backend::Sqlite(Mutex::new(conn)),
        })
    }

    /// Browser only: open an in-memory database and load a snapshot taken earlier with
    /// [`snapshot`](Self::snapshot). The browser has no file system, so the page keeps the
    /// bytes (IndexedDB) and hands them back on the next visit.
    #[cfg(target_arch = "wasm32")]
    pub fn open_from_snapshot(bytes: &[u8]) -> Result<Self, StoreError> {
        let mut conn = Connection::open_in_memory()?;
        conn.deserialize_read_exact(rusqlite::MAIN_DB, bytes, bytes.len(), false)?;
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;",
        )?;
        // Touch the schema so corrupt bytes fail here, not on first use.
        conn.query_row("SELECT count(*) FROM sqlite_master;", [], |r| {
            r.get::<_, i64>(0)
        })?;
        Ok(Self {
            backend: Backend::Sqlite(Mutex::new(conn)),
        })
    }

    /// Browser only: the whole database as one byte image for
    /// [`open_from_snapshot`](Self::open_from_snapshot). A database with no tables yet has
    /// no image and returns an error.
    #[cfg(target_arch = "wasm32")]
    pub fn snapshot(&self) -> Result<Vec<u8>, StoreError> {
        let mut conn = self.sqlite()?;
        let data = conn.serialize(rusqlite::MAIN_DB)?;
        Ok(data.to_vec())
    }

    /// Open a disk-backed SQLite database (.dbcraft, .sqlite, .db).
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StoreError> {
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;",
        )?;
        Ok(Self {
            backend: Backend::Sqlite(Mutex::new(conn)),
        })
    }

    /// Open an existing database file that may belong to another application.
    ///
    /// Unlike [`open`](Self::open) this never creates the file and never changes
    /// its journal mode (switching a foreign database to WAL is a persistent change
    /// the user did not ask for). Fails early if the file is not an SQLite database.
    pub fn open_existing(path: impl AsRef<Path>) -> Result<Self, StoreError> {
        let path = path.as_ref();
        if !path.is_file() {
            return Err(StoreError::NotFound(format!(
                "database file '{}' does not exist",
                path.display()
            )));
        }
        let conn = Connection::open_with_flags(
            path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE | rusqlite::OpenFlags::SQLITE_OPEN_URI,
        )?;
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;",
        )?;
        // Touch the schema so a non-database file fails here, not on first use.
        conn.query_row("SELECT count(*) FROM sqlite_master;", [], |r| {
            r.get::<_, i64>(0)
        })?;
        Ok(Self {
            backend: Backend::Sqlite(Mutex::new(conn)),
        })
    }

    /// Execute raw DDL or mutation SQL without returning rows.
    pub fn execute(&self, sql: &str) -> Result<usize, StoreError> {
        if let Some(p) = self.postgres() {
            return p.execute(sql);
        }
        let conn = self.sqlite()?;
        conn.execute_batch(sql)?;
        Ok(conn.changes() as usize)
    }

    /// Execute a SELECT query and return structured JSON rows and columns.
    pub fn query(&self, sql: &str) -> Result<QueryResult, StoreError> {
        if let Some(p) = self.postgres() {
            return p.query(sql);
        }
        self.sqlite_query(sql, &[])
    }

    /// Run one SELECT with values bound to `?1`, `?2`... (never spliced into the SQL);
    /// rows come back as JSON like [`query`](Self::query).
    pub fn query_params(
        &self,
        sql: &str,
        params: &[serde_json::Value],
    ) -> Result<QueryResult, StoreError> {
        if let Some(p) = self.postgres() {
            return p.query_params(sql, params);
        }
        let values: Vec<rusqlite::types::Value> = params.iter().map(json_to_sqlite_value).collect();
        self.sqlite_query(sql, &values)
    }

    fn sqlite_query(
        &self,
        sql: &str,
        params: &[rusqlite::types::Value],
    ) -> Result<QueryResult, StoreError> {
        let conn = self.sqlite()?;

        let mut stmt = conn.prepare(sql)?;
        let col_count = stmt.column_count();
        let mut columns = Vec::with_capacity(col_count);
        for col in stmt.column_names() {
            columns.push(col.to_string());
        }

        let mut rows = Vec::new();
        let mut query_rows = stmt.query(rusqlite::params_from_iter(params.iter()))?;

        while let Some(row) = query_rows.next()? {
            let mut row_values = Vec::with_capacity(col_count);
            for i in 0..col_count {
                let val_ref = row.get_ref(i)?;
                let json_val = match val_ref {
                    ValueRef::Null => serde_json::Value::Null,
                    ValueRef::Integer(n) => serde_json::Value::Number(n.into()),
                    ValueRef::Real(f) => serde_json::Number::from_f64(f)
                        .map(serde_json::Value::Number)
                        .unwrap_or(serde_json::Value::Null),
                    ValueRef::Text(s) => {
                        let text = String::from_utf8_lossy(s).to_string();
                        serde_json::Value::String(text)
                    }
                    ValueRef::Blob(b) => {
                        let hex = b
                            .iter()
                            .map(|byte| format!("{:02x}", byte))
                            .collect::<String>();
                        serde_json::Value::String(format!("0x{hex}"))
                    }
                };
                row_values.push(json_val);
            }
            rows.push(row_values);
        }

        let row_count = rows.len();
        Ok(QueryResult {
            columns,
            rows,
            row_count,
        })
    }

    /// Update a single cell identifying the target row by its primary key column.
    pub fn update_cell(
        &self,
        table: &str,
        pk_col: &str,
        pk_val: &serde_json::Value,
        col: &str,
        new_val: &serde_json::Value,
    ) -> Result<usize, StoreError> {
        if !table.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(StoreError::InvalidInput(format!(
                "invalid table name '{table}'"
            )));
        }
        if !pk_col
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return Err(StoreError::InvalidInput(format!(
                "invalid primary key column '{pk_col}'"
            )));
        }
        if !col.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(StoreError::InvalidInput(format!(
                "invalid target column '{col}'"
            )));
        }

        let sql = format!("UPDATE \"{table}\" SET \"{col}\" = ?1 WHERE \"{pk_col}\" = ?2;");
        if let Some(p) = self.postgres() {
            return p.execute_params(&sql, &[new_val.clone(), pk_val.clone()]);
        }
        let conn = self.sqlite()?;
        let mut stmt = conn.prepare(&sql)?;
        let val_param = json_to_sqlite_value(new_val);
        let pk_param = json_to_sqlite_value(pk_val);

        let rows = stmt.execute(rusqlite::params![val_param, pk_param])?;
        Ok(rows)
    }

    /// Execute one statement with bound parameters (`?1`, `?2`, ...). Values are never
    /// spliced into the SQL text. Returns the number of rows changed.
    pub fn execute_params(
        &self,
        sql: &str,
        params: &[serde_json::Value],
    ) -> Result<usize, StoreError> {
        if let Some(p) = self.postgres() {
            return p.execute_params(sql, params);
        }
        let values: Vec<rusqlite::types::Value> = params.iter().map(json_to_sqlite_value).collect();
        self.execute_raw_params(sql, &values)
    }

    /// Like [`execute_params`](Self::execute_params), but also returns the new row id:
    /// SQLite `last_insert_rowid()` read under the same lock, Postgres `lastval()` in the
    /// same session (`None` when the table has no sequence).
    pub fn insert_params(
        &self,
        sql: &str,
        params: &[serde_json::Value],
    ) -> Result<(usize, Option<i64>), StoreError> {
        if let Some(p) = self.postgres() {
            return p.insert_params(sql, params, None);
        }
        let values: Vec<rusqlite::types::Value> = params.iter().map(json_to_sqlite_value).collect();
        let conn = self.sqlite()?;
        let changed = conn.execute(sql, rusqlite::params_from_iter(values.iter()))?;
        Ok((changed, Some(conn.last_insert_rowid())))
    }

    /// Insert and return the new row id, using the table's primary key column where the
    /// engine needs it (`RETURNING` on Postgres/Doltgres; SQLite uses its rowid).
    pub fn insert_params_with_pk(
        &self,
        sql: &str,
        params: &[serde_json::Value],
        pk_col: Option<&str>,
    ) -> Result<(usize, Option<i64>), StoreError> {
        if let Some(p) = self.postgres() {
            return p.insert_params(sql, params, pk_col);
        }
        self.insert_params(sql, params)
    }

    /// Run `statements` (SQL, bound values) in one transaction: all of them take effect
    /// or none do. Returns the rows changed by each. On failure everything is rolled back
    /// and the error carries the 0-based index of the statement that failed.
    pub fn transaction(
        &self,
        statements: &[(String, Vec<serde_json::Value>)],
    ) -> Result<Vec<usize>, (usize, StoreError)> {
        if let Some(p) = self.postgres() {
            return p.transaction(statements);
        }
        let conn = self.sqlite().map_err(|e| (0, e))?;
        conn.execute_batch("BEGIN IMMEDIATE")
            .map_err(|e| (0, StoreError::from(e)))?;
        let mut counts = Vec::with_capacity(statements.len());
        for (i, (sql, params)) in statements.iter().enumerate() {
            let values: Vec<rusqlite::types::Value> =
                params.iter().map(json_to_sqlite_value).collect();
            match conn.execute(sql, rusqlite::params_from_iter(values.iter())) {
                Ok(n) => counts.push(n),
                Err(e) => {
                    let _ = conn.execute_batch("ROLLBACK");
                    return Err((i, e.into()));
                }
            }
        }
        if let Err(e) = conn.execute_batch("COMMIT") {
            let _ = conn.execute_batch("ROLLBACK");
            return Err((statements.len(), e.into()));
        }
        Ok(counts)
    }

    /// Execute one statement with already-typed SQLite values (lossless: BLOBs stay BLOBs).
    pub fn execute_raw_params(
        &self,
        sql: &str,
        params: &[rusqlite::types::Value],
    ) -> Result<usize, StoreError> {
        let conn = self.sqlite()?;
        let changed = conn.execute(sql, rusqlite::params_from_iter(params.iter()))?;
        Ok(changed)
    }

    /// Compile (but do not run) one SQL statement. Returns whether it is read-only.
    /// Fails on syntax errors, unknown tables/columns, and on more than one statement.
    pub fn check_statement(&self, sql: &str) -> Result<bool, StoreError> {
        if let Some(p) = self.postgres() {
            return p.check_statement(sql);
        }
        let conn = self.sqlite()?;
        let stmt = conn.prepare(sql)?;
        Ok(stmt.readonly())
    }

    /// Run a SELECT and return column names plus rows as native SQLite values.
    /// Unlike [`query`](Self::query) nothing is converted for display, so BLOBs,
    /// REALs and very large integers survive a copy unchanged.
    pub fn query_raw(
        &self,
        sql: &str,
    ) -> Result<(Vec<String>, Vec<Vec<rusqlite::types::Value>>), StoreError> {
        let conn = self.sqlite()?;
        let mut stmt = conn.prepare(sql)?;
        let col_count = stmt.column_count();
        let columns: Vec<String> = stmt.column_names().map(|c| c.to_string()).collect();
        let mut rows = Vec::new();
        let mut query_rows = stmt.query([])?;
        while let Some(row) = query_rows.next()? {
            let mut values = Vec::with_capacity(col_count);
            for i in 0..col_count {
                values.push(row.get::<_, rusqlite::types::Value>(i)?);
            }
            rows.push(values);
        }
        Ok((columns, rows))
    }

    /// Discover the primary key column name for a given table, if one exists.
    pub fn get_primary_key(&self, table_name: &str) -> Result<Option<String>, StoreError> {
        let schema = self.table_schema(table_name)?;
        Ok(schema.columns.into_iter().find(|c| c.pk).map(|c| c.name))
    }

    /// List all non-internal user tables in the database.
    pub fn list_tables(&self) -> Result<Vec<String>, StoreError> {
        if let Some(p) = self.postgres() {
            return p.list_tables();
        }
        let conn = self.sqlite()?;
        let mut stmt = conn.prepare(
            "SELECT name FROM sqlite_master 
             WHERE type='table' AND name NOT LIKE 'sqlite_%' AND name NOT LIKE '_dbcraft_%'
             ORDER BY name ASC;",
        )?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut tables = Vec::new();
        for r in rows {
            tables.push(r?);
        }
        Ok(tables)
    }

    fn ensure_perspectives_table(conn: &rusqlite::Connection) -> Result<(), StoreError> {
        conn.execute(
            "CREATE TABLE IF NOT EXISTS _dbcraft_perspectives (
                name TEXT PRIMARY KEY,
                root_table TEXT NOT NULL,
                spec_json TEXT NOT NULL,
                updated_at TEXT NOT NULL DEFAULT (datetime('now'))
            );",
            [],
        )?;
        Ok(())
    }

    /// Save or update a named Relational Canvas perspective in SQLite.
    pub fn save_perspective(
        &self,
        name: &str,
        root_table: &str,
        spec_json: &str,
    ) -> Result<(), StoreError> {
        let conn = self.sqlite()?;
        Self::ensure_perspectives_table(&conn)?;
        conn.execute(
            "INSERT OR REPLACE INTO _dbcraft_perspectives (name, root_table, spec_json, updated_at)
             VALUES (?1, ?2, ?3, datetime('now'));",
            rusqlite::params![name, root_table, spec_json],
        )?;
        Ok(())
    }

    /// List all saved Relational Canvas perspectives ordered by most recently updated.
    pub fn list_perspectives(&self) -> Result<Vec<(String, String, String)>, StoreError> {
        // Perspectives live in a `_dbcraft_perspectives` table; DatabaseCraft does not
        // create its own tables inside someone's server database, so none on Postgres.
        if self.postgres().is_some() {
            return Ok(Vec::new());
        }
        let conn = self.sqlite()?;
        Self::ensure_perspectives_table(&conn)?;
        let mut stmt = conn.prepare(
            "SELECT name, root_table, spec_json FROM _dbcraft_perspectives ORDER BY updated_at DESC, name ASC;",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Delete a saved Relational Canvas perspective by name.
    pub fn delete_perspective(&self, name: &str) -> Result<(), StoreError> {
        let conn = self.sqlite()?;
        Self::ensure_perspectives_table(&conn)?;
        conn.execute(
            "DELETE FROM _dbcraft_perspectives WHERE name = ?1;",
            rusqlite::params![name],
        )?;
        Ok(())
    }

    fn validate_ident(name: &str) -> Result<(), StoreError> {
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(StoreError::InvalidInput(format!(
                "identifier '{name}' must be non-empty alphanumeric/underscore"
            )));
        }
        Ok(())
    }

    fn sanitize_col_name(raw: &str, idx: usize) -> String {
        let mut out: String = raw
            .trim()
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        while out.starts_with('_') {
            out.remove(0);
        }
        if out.is_empty() {
            return format!("col_{idx}");
        }
        if out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            out = format!("col_{out}");
        }
        out
    }

    fn parse_csv_line(line: &str) -> Vec<String> {
        let mut fields = Vec::new();
        let mut cur = String::new();
        let mut in_quotes = false;
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            if in_quotes {
                if c == '"' {
                    if chars.peek() == Some(&'"') {
                        chars.next();
                        cur.push('"');
                    } else {
                        in_quotes = false;
                    }
                } else {
                    cur.push(c);
                }
            } else if c == '"' {
                in_quotes = true;
            } else if c == ',' {
                fields.push(cur.trim().to_string());
                cur.clear();
            } else {
                cur.push(c);
            }
        }
        fields.push(cur.trim().to_string());
        fields
    }

    fn infer_sqlite_type(samples: &[&str]) -> &'static str {
        let non_empty: Vec<&str> = samples.iter().copied().filter(|s| !s.is_empty()).collect();
        if non_empty.is_empty() {
            return "TEXT";
        }
        if non_empty.iter().all(|s| s.parse::<i64>().is_ok()) {
            return "INTEGER";
        }
        if non_empty.iter().all(|s| s.parse::<f64>().is_ok()) {
            return "REAL";
        }
        "TEXT"
    }

    /// Import a CSV string into a SQLite table, inferring column types and inserting in a transaction.
    pub fn import_csv_str(&self, table_name: &str, csv_content: &str) -> Result<usize, StoreError> {
        self.sqlite_only("CSV import")?;
        Self::validate_ident(table_name)?;
        let lines: Vec<&str> = csv_content
            .lines()
            .map(|l| l.trim_end_matches('\r'))
            .filter(|l| !l.trim().is_empty())
            .collect();
        if lines.is_empty() {
            return Err(StoreError::InvalidInput("CSV content is empty".to_string()));
        }

        let raw_headers = Self::parse_csv_line(lines[0]);
        if raw_headers.is_empty() {
            return Err(StoreError::InvalidInput(
                "CSV header row is empty".to_string(),
            ));
        }
        let col_names: Vec<String> = raw_headers
            .iter()
            .enumerate()
            .map(|(i, h)| Self::sanitize_col_name(h, i))
            .collect();

        let data_rows: Vec<Vec<String>> =
            lines[1..].iter().map(|l| Self::parse_csv_line(l)).collect();

        let mut col_defs = Vec::new();
        for (idx, col) in col_names.iter().enumerate() {
            let samples: Vec<&str> = data_rows
                .iter()
                .filter_map(|r| r.get(idx).map(|s| s.as_str()))
                .collect();
            let ty = Self::infer_sqlite_type(&samples);
            col_defs.push(format!("\"{col}\" {ty}"));
        }

        let conn = self.sqlite()?;

        let has_id = col_names.iter().any(|c| c.eq_ignore_ascii_case("id"));
        let create_sql = if has_id {
            format!(
                "CREATE TABLE IF NOT EXISTS \"{table_name}\" ({});",
                col_defs.join(", ")
            )
        } else {
            format!(
                "CREATE TABLE IF NOT EXISTS \"{table_name}\" (id INTEGER PRIMARY KEY AUTOINCREMENT, {});",
                col_defs.join(", ")
            )
        };
        conn.execute(&create_sql, [])?;

        let quoted_cols: Vec<String> = col_names.iter().map(|c| format!("\"{c}\"")).collect();
        let placeholders: Vec<String> = (1..=col_names.len()).map(|i| format!("?{i}")).collect();
        let insert_sql = format!(
            "INSERT INTO \"{table_name}\" ({}) VALUES ({});",
            quoted_cols.join(", "),
            placeholders.join(", ")
        );

        conn.execute("BEGIN IMMEDIATE;", [])?;
        let mut inserted = 0usize;
        for row in &data_rows {
            let mut params: Vec<rusqlite::types::Value> = Vec::with_capacity(col_names.len());
            for idx in 0..col_names.len() {
                let raw = row.get(idx).map(|s| s.as_str()).unwrap_or("");
                if raw.is_empty() {
                    params.push(rusqlite::types::Value::Null);
                } else if let Ok(n) = raw.parse::<i64>() {
                    params.push(rusqlite::types::Value::Integer(n));
                } else if let Ok(f) = raw.parse::<f64>() {
                    params.push(rusqlite::types::Value::Real(f));
                } else {
                    params.push(rusqlite::types::Value::Text(raw.to_string()));
                }
            }
            conn.execute(&insert_sql, rusqlite::params_from_iter(params.iter()))?;
            inserted += 1;
        }
        conn.execute("COMMIT;", [])?;

        Ok(inserted)
    }

    /// Import a JSON array of objects into a SQLite table in a single transaction.
    pub fn import_json_str(
        &self,
        table_name: &str,
        json_content: &str,
    ) -> Result<usize, StoreError> {
        self.sqlite_only("JSON import")?;
        Self::validate_ident(table_name)?;
        let parsed: serde_json::Value = serde_json::from_str(json_content)
            .map_err(|e| StoreError::InvalidInput(format!("invalid JSON: {e}")))?;
        let arr = parsed.as_array().ok_or_else(|| {
            StoreError::InvalidInput("JSON root must be an array of objects".to_string())
        })?;
        if arr.is_empty() {
            return Err(StoreError::InvalidInput("JSON array is empty".to_string()));
        }

        let mut raw_keys: Vec<String> = Vec::new();
        for item in arr {
            if let Some(obj) = item.as_object() {
                for k in obj.keys() {
                    if !raw_keys.contains(k) {
                        raw_keys.push(k.clone());
                    }
                }
            }
        }
        if raw_keys.is_empty() {
            return Err(StoreError::InvalidInput(
                "JSON array contains no object keys".to_string(),
            ));
        }

        let col_names: Vec<String> = raw_keys
            .iter()
            .enumerate()
            .map(|(i, k)| Self::sanitize_col_name(k, i))
            .collect();

        let col_defs: Vec<String> = col_names
            .iter()
            .enumerate()
            .map(|(idx, col)| {
                let raw_key = &raw_keys[idx];
                let mut is_int = true;
                let mut is_real = true;
                let mut has_val = false;
                for item in arr {
                    if let Some(v) = item.get(raw_key) {
                        if v.is_null() {
                            continue;
                        }
                        has_val = true;
                        if !v.is_i64() && !v.is_u64() {
                            is_int = false;
                        }
                        if !v.is_number() {
                            is_real = false;
                        }
                    }
                }
                let ty = if !has_val {
                    "TEXT"
                } else if is_int {
                    "INTEGER"
                } else if is_real {
                    "REAL"
                } else {
                    "TEXT"
                };
                format!("\"{col}\" {ty}")
            })
            .collect();

        let conn = self.sqlite()?;

        let has_id = col_names.iter().any(|c| c.eq_ignore_ascii_case("id"));
        let create_sql = if has_id {
            format!(
                "CREATE TABLE IF NOT EXISTS \"{table_name}\" ({});",
                col_defs.join(", ")
            )
        } else {
            format!(
                "CREATE TABLE IF NOT EXISTS \"{table_name}\" (id INTEGER PRIMARY KEY AUTOINCREMENT, {});",
                col_defs.join(", ")
            )
        };
        conn.execute(&create_sql, [])?;

        let quoted_cols: Vec<String> = col_names.iter().map(|c| format!("\"{c}\"")).collect();
        let placeholders: Vec<String> = (1..=col_names.len()).map(|i| format!("?{i}")).collect();
        let insert_sql = format!(
            "INSERT INTO \"{table_name}\" ({}) VALUES ({});",
            quoted_cols.join(", "),
            placeholders.join(", ")
        );

        conn.execute("BEGIN IMMEDIATE;", [])?;
        let mut inserted = 0usize;
        for item in arr {
            let mut params: Vec<rusqlite::types::Value> = Vec::with_capacity(raw_keys.len());
            for raw_key in &raw_keys {
                let val = item.get(raw_key).unwrap_or(&serde_json::Value::Null);
                let sql_val = match val {
                    serde_json::Value::Null => rusqlite::types::Value::Null,
                    serde_json::Value::Bool(b) => {
                        rusqlite::types::Value::Integer(if *b { 1 } else { 0 })
                    }
                    serde_json::Value::Number(n) => {
                        if let Some(i) = n.as_i64() {
                            rusqlite::types::Value::Integer(i)
                        } else if let Some(f) = n.as_f64() {
                            rusqlite::types::Value::Real(f)
                        } else {
                            rusqlite::types::Value::Text(n.to_string())
                        }
                    }
                    serde_json::Value::String(s) => rusqlite::types::Value::Text(s.clone()),
                    other => rusqlite::types::Value::Text(other.to_string()),
                };
                params.push(sql_val);
            }
            conn.execute(&insert_sql, rusqlite::params_from_iter(params.iter()))?;
            inserted += 1;
        }
        conn.execute("COMMIT;", [])?;

        Ok(inserted)
    }

    /// Inspect columns and foreign keys for a specific table.
    pub fn table_schema(&self, table_name: &str) -> Result<TableSchema, StoreError> {
        if let Some(p) = self.postgres() {
            // Name travels as a bound parameter there; no identifier fence needed.
            return p.table_schema(table_name);
        }
        // The name is a bound parameter of the table-valued PRAGMA functions, so any
        // table name works ("Order Items", "2024-sales") and nothing reaches the SQL text.
        let conn = self.sqlite()?;

        // 1. Columns
        let mut col_stmt = conn.prepare("SELECT * FROM pragma_table_info(?1);")?;
        let col_rows = col_stmt.query_map([table_name], |row| {
            Ok(ColumnInfo {
                cid: row.get(0)?,
                name: row.get(1)?,
                data_type: row.get(2)?,
                notnull: row.get::<_, i64>(3)? != 0,
                dflt_value: row.get(4)?,
                pk: row.get::<_, i64>(5)? != 0,
            })
        })?;

        let mut columns = Vec::new();
        for col in col_rows {
            columns.push(col?);
        }

        // 2. Foreign keys
        let mut fk_stmt = conn.prepare("SELECT * FROM pragma_foreign_key_list(?1);")?;
        let fk_rows = fk_stmt.query_map([table_name], |row| {
            Ok(ForeignKeyInfo {
                id: row.get(0)?,
                seq: row.get(1)?,
                table: row.get(2)?,
                from: row.get(3)?,
                to: row.get(4)?,
            })
        })?;

        let mut foreign_keys = Vec::new();
        for fk in fk_rows {
            foreign_keys.push(fk?);
        }

        Ok(TableSchema {
            name: table_name.to_string(),
            columns,
            foreign_keys,
        })
    }

    /// Inspect the entire database schema (all tables, columns, foreign keys).
    pub fn inspect_all(&self) -> Result<FullSchema, StoreError> {
        let tables = self.list_tables()?;
        let mut schemas = Vec::with_capacity(tables.len());
        for table in tables {
            schemas.push(self.table_schema(&table)?);
        }
        Ok(FullSchema { tables: schemas })
    }

    /// Initialize a vector table for dense vector embeddings.
    pub fn init_vector_table(
        &self,
        table_name: &str,
        _dimensions: usize,
    ) -> Result<(), StoreError> {
        self.sqlite_only("the vector store")?;
        if !table_name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return Err(StoreError::InvalidInput(format!(
                "table name '{table_name}' contains illegal characters"
            )));
        }
        let sql = format!(
            "CREATE TABLE IF NOT EXISTS \"{table_name}\" (
                id INTEGER PRIMARY KEY,
                vector BLOB NOT NULL,
                dimensions INTEGER NOT NULL,
                metadata TEXT
            );"
        );
        self.execute(&sql)?;
        Ok(())
    }

    /// Insert or replace a vector embedding with associated JSON metadata.
    pub fn insert_vector(
        &self,
        table_name: &str,
        id: i64,
        vector: &[f32],
        metadata: &serde_json::Value,
    ) -> Result<(), StoreError> {
        self.sqlite_only("the vector store")?;
        if !table_name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return Err(StoreError::InvalidInput(format!(
                "table name '{table_name}' contains illegal characters"
            )));
        }
        let packed = pack_vector(vector);
        let meta_str = metadata.to_string();
        let dims = vector.len() as i64;

        let conn = self.sqlite()?;
        let sql = format!("INSERT OR REPLACE INTO \"{table_name}\" (id, vector, dimensions, metadata) VALUES (?, ?, ?, ?);");
        let mut stmt = conn.prepare(&sql)?;
        stmt.execute(rusqlite::params![id, packed, dims, meta_str])?;
        Ok(())
    }

    /// Execute a dense vector similarity search across a vector table.
    pub fn search_vector(
        &self,
        table_name: &str,
        query_vec: &[f32],
        metric: VectorMetric,
        top_k: usize,
    ) -> Result<Vec<VectorMatch>, StoreError> {
        self.sqlite_only("the vector store")?;
        if !table_name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return Err(StoreError::InvalidInput(format!(
                "table name '{table_name}' contains illegal characters"
            )));
        }
        let conn = self.sqlite()?;
        let sql = format!("SELECT id, vector, metadata FROM \"{table_name}\";");
        let mut stmt = conn.prepare(&sql)?;

        let mut matches = Vec::new();
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let id: i64 = row.get(0)?;
            let blob: Vec<u8> = row.get(1)?;
            let meta_str: Option<String> = row.get(2)?;
            let candidate_vec = unpack_vector(&blob);

            let score = match metric {
                VectorMetric::Cosine => cosine_similarity(query_vec, &candidate_vec),
                VectorMetric::DotProduct => dot_product(query_vec, &candidate_vec),
                VectorMetric::L2 => {
                    let dist = l2_distance(query_vec, &candidate_vec);
                    1.0 / (1.0 + dist) // normalize distance to [0, 1] similarity
                }
            };

            let metadata = meta_str
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or(serde_json::Value::Null);

            matches.push(VectorMatch {
                id,
                score,
                metadata,
            });
        }

        // Sort descending by score
        matches.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        matches.truncate(top_k);
        Ok(matches)
    }

    /// Initialize an SQLite FTS5 full-text search table for sparse keyword indexing.
    pub fn init_fts(&self, fts_table: &str, columns: &[&str]) -> Result<(), StoreError> {
        self.sqlite_only("FTS5 full-text search")?;
        if !fts_table
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return Err(StoreError::InvalidInput(format!(
                "fts table name '{fts_table}' contains illegal characters"
            )));
        }
        let cols_sql = columns
            .iter()
            .map(|c| format!("\"{}\"", c))
            .collect::<Vec<_>>()
            .join(", ");
        let sql =
            format!("CREATE VIRTUAL TABLE IF NOT EXISTS \"{fts_table}\" USING fts5({cols_sql});");
        self.execute(&sql)?;
        Ok(())
    }

    /// Execute an SQLite FTS5 full-text search returning matches ranked by BM25.
    pub fn search_fts(
        &self,
        fts_table: &str,
        query: &str,
        top_k: usize,
    ) -> Result<Vec<FtsMatch>, StoreError> {
        self.sqlite_only("FTS5 full-text search")?;
        if !fts_table
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return Err(StoreError::InvalidInput(format!(
                "fts table name '{fts_table}' contains illegal characters"
            )));
        }
        let conn = self.sqlite()?;
        let sql = format!(
            "SELECT rowid, rank FROM \"{fts_table}\" WHERE \"{fts_table}\" MATCH ? ORDER BY rank LIMIT ?;"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params![query, top_k as i64], |row| {
            Ok(FtsMatch {
                id: row.get(0)?,
                rank: row.get(1)?,
                snippet: String::new(),
            })
        })?;

        let mut matches = Vec::new();
        for r in rows {
            matches.push(r?);
        }
        Ok(matches)
    }

    /// Execute a Hybrid RAG search: combines dense vector similarity with sparse BM25 keyword matching via Reciprocal Rank Fusion (RRF).
    pub fn hybrid_search(
        &self,
        vector_table: &str,
        fts_table: &str,
        query_text: &str,
        query_vec: &[f32],
        top_k: usize,
        rrf_k: f64,
    ) -> Result<Vec<HybridMatch>, StoreError> {
        self.sqlite_only("hybrid search")?;
        let vector_hits =
            self.search_vector(vector_table, query_vec, VectorMetric::Cosine, top_k * 2)?;
        let fts_hits = self
            .search_fts(fts_table, query_text, top_k * 2)
            .unwrap_or_default();

        let mut rrf_scores: std::collections::HashMap<
            i64,
            (f64, Option<f32>, Option<f64>, serde_json::Value),
        > = std::collections::HashMap::new();

        for (rank, hit) in vector_hits.iter().enumerate() {
            let rrf_inc = 1.0 / (rrf_k + (rank as f64 + 1.0));
            let entry = rrf_scores
                .entry(hit.id)
                .or_insert((0.0, None, None, hit.metadata.clone()));
            entry.0 += rrf_inc;
            entry.1 = Some(hit.score);
        }

        for (rank, hit) in fts_hits.iter().enumerate() {
            let rrf_inc = 1.0 / (rrf_k + (rank as f64 + 1.0));
            let entry =
                rrf_scores
                    .entry(hit.id)
                    .or_insert((0.0, None, None, serde_json::Value::Null));
            entry.0 += rrf_inc;
            entry.2 = Some(hit.rank);
        }

        let mut hybrid_matches = Vec::new();
        for (id, (score, vec_score, fts_rank, meta)) in rrf_scores {
            hybrid_matches.push(HybridMatch {
                id,
                rrf_score: score,
                vector_score: vec_score,
                fts_rank,
                metadata: meta,
            });
        }

        hybrid_matches.sort_by(|a, b| {
            b.rrf_score
                .partial_cmp(&a.rrf_score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        hybrid_matches.truncate(top_k);
        Ok(hybrid_matches)
    }

    /// Vacuum the database to reclaim space and defragment.
    pub fn vacuum(&self) -> Result<(), StoreError> {
        if let Some(p) = self.postgres() {
            // Doltgres has no VACUUM; its space reclamation is Dolt garbage collection.
            let (_, dolt, _) = p.engine_info()?;
            if dolt.is_some() {
                p.query("SELECT dolt_gc()")?;
            } else {
                p.execute("VACUUM")?;
            }
            return Ok(());
        }
        self.execute("VACUUM;")?;
        Ok(())
    }

    /// Backup the database into another file using SQLite VACUUM INTO.
    pub fn backup_into(&self, target_path: &str) -> Result<(), StoreError> {
        self.sqlite_only("Save Copy As (VACUUM INTO)")?;
        self.execute_params(
            "VACUUM INTO ?1",
            &[serde_json::Value::String(target_path.to_string())],
        )?;
        Ok(())
    }

    /// Drop internal `_dbcraft_*` metadata tables (used when producing clean external exports).
    pub fn drop_internal_tables(&self) -> Result<Vec<String>, StoreError> {
        self.sqlite_only("internal-table cleanup")?;
        let conn = self.sqlite()?;
        let mut stmt = conn.prepare(
            "SELECT name FROM sqlite_master
             WHERE type='table' AND name LIKE '_dbcraft_%'
             ORDER BY name ASC;",
        )?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut tables = Vec::new();
        for r in rows {
            tables.push(r?);
        }
        drop(stmt);

        let mut dropped = Vec::new();
        for name in tables {
            Self::validate_ident(&name)?;
            conn.execute(&format!("DROP TABLE IF EXISTS \"{name}\";"), [])?;
            dropped.push(name);
        }
        Ok(dropped)
    }

    /// List existing indexes for a given table.
    pub fn list_indexes(&self, table_name: &str) -> Result<Vec<String>, StoreError> {
        self.sqlite_only("index listing")?;
        if !table_name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return Err(StoreError::InvalidInput(format!(
                "table name '{table_name}' contains illegal characters"
            )));
        }
        let qr = self.query(&format!("PRAGMA index_list(\"{table_name}\");"))?;
        let mut idxs = Vec::new();
        for row in qr.rows {
            if let Some(val) = row.get(1) {
                if let Some(s) = val.as_str() {
                    idxs.push(s.to_string());
                }
            }
        }
        Ok(idxs)
    }

    /// Profile table columns for distribution, null counts, and distinct cardinality.
    pub fn profile_table(&self, table_name: &str) -> Result<TableProfile, StoreError> {
        self.sqlite_only("the data profiler")?;
        let schema = self.table_schema(table_name)?;
        let count_qr = self.query(&format!("SELECT COUNT(*) FROM \"{table_name}\";"))?;
        let total_rows = count_qr
            .rows
            .first()
            .and_then(|r| r.first())
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as usize;

        let mut columns = Vec::with_capacity(schema.columns.len());
        for col in &schema.columns {
            let col_name = &col.name;
            let stat_sql = format!(
                "SELECT \
                    COUNT(CASE WHEN \"{col_name}\" IS NULL THEN 1 END) AS null_cnt, \
                    COUNT(DISTINCT \"{col_name}\") AS dist_cnt, \
                    MIN(\"{col_name}\") AS min_val, \
                    MAX(\"{col_name}\") AS max_val \
                 FROM \"{table_name}\";"
            );
            let stat_qr = self.query(&stat_sql)?;
            let (null_count, distinct_count, min_val, max_val) =
                if let Some(row) = stat_qr.rows.first() {
                    let nulls = row.first().and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                    let dist = row.get(1).and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                    let min_str = row.get(2).filter(|v| !v.is_null()).map(|v| v.to_string());
                    let max_str = row.get(3).filter(|v| !v.is_null()).map(|v| v.to_string());
                    (nulls, dist, min_str, max_str)
                } else {
                    (0, 0, None, None)
                };

            columns.push(ColumnProfile {
                name: col_name.clone(),
                data_type: col.data_type.clone(),
                null_count,
                distinct_count,
                min_value: min_val,
                max_value: max_val,
            });
        }

        Ok(TableProfile {
            table: table_name.to_string(),
            total_rows,
            columns,
        })
    }

    /// Run comprehensive PRAGMA integrity_check and PRAGMA foreign_key_check.
    pub fn diagnose(&self) -> Result<DiagnosticReport, StoreError> {
        self.sqlite_only("the database doctor")?;
        // 1. Run PRAGMA integrity_check
        let integrity_qr = self.query("PRAGMA integrity_check;")?;
        let mut integrity_errors = Vec::new();
        let mut integrity_ok = true;

        for row in &integrity_qr.rows {
            if let Some(val) = row.first() {
                if let Some(msg) = val.as_str() {
                    if msg.to_lowercase() != "ok" {
                        integrity_ok = false;
                        integrity_errors.push(msg.to_string());
                    }
                }
            }
        }

        // 2. Run PRAGMA foreign_key_check
        let fk_qr = self.query("PRAGMA foreign_key_check;")?;
        let mut fk_violations = Vec::new();

        for row in &fk_qr.rows {
            if let (Some(tbl), Some(rowid_val), Some(target_tbl), Some(fkid_val)) =
                (row.first(), row.get(1), row.get(2), row.get(3))
            {
                let table = tbl.as_str().unwrap_or("unknown").to_string();
                let rowid = rowid_val.as_i64().unwrap_or(0);
                let target_table = target_tbl.as_str().unwrap_or("unknown").to_string();
                let fkid = fkid_val.as_i64().unwrap_or(0);

                fk_violations.push(FkViolation {
                    table,
                    rowid,
                    target_table,
                    fkid,
                });
            }
        }

        let tables = self.list_tables()?;
        let is_healthy = integrity_ok && fk_violations.is_empty();
        let status = if !integrity_ok {
            "CORRUPTED".to_string()
        } else if !fk_violations.is_empty() {
            "DEGRADED".to_string()
        } else {
            "HEALTHY".to_string()
        };

        Ok(DiagnosticReport {
            is_healthy,
            integrity_ok,
            integrity_errors,
            fk_violations,
            total_tables: tables.len(),
            status,
        })
    }

    /// Rebuild all indexes in the database.
    pub fn reindex_all(&self) -> Result<(), StoreError> {
        self.sqlite_only("REINDEX")?;
        self.execute("REINDEX;")?;
        Ok(())
    }

    /// Purge orphaned foreign key rows that violate relational constraints.
    pub fn purge_foreign_key_orphans(&self) -> Result<usize, StoreError> {
        self.sqlite_only("orphan purge")?;
        let diag = self.diagnose()?;
        let mut total_purged = 0;

        for violation in &diag.fk_violations {
            if !violation
                .table
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_')
            {
                continue;
            }
            let delete_sql = format!(
                "DELETE FROM \"{}\" WHERE rowid = {};",
                violation.table, violation.rowid
            );
            if let Ok(affected) = self.execute(&delete_sql) {
                total_purged += affected;
            }
        }

        Ok(total_purged)
    }

    /// Execute automated database repair sequence (REINDEX + purge orphans + VACUUM).
    pub fn auto_repair(&self) -> Result<RepairReport, StoreError> {
        self.sqlite_only("auto repair")?;
        // Step 1: Reindex
        let reindex_ok = self.reindex_all().is_ok();

        // Step 2: Purge orphaned FK rows
        let orphans_purged = self.purge_foreign_key_orphans().unwrap_or(0);

        // Step 3: Vacuum defragmentation
        let vacuum_ok = self.vacuum().is_ok();

        // Verify final state
        let final_diag = self.diagnose()?;

        Ok(RepairReport {
            action_taken: "auto_repair (REINDEX + PURGE_ORPHANS + VACUUM)".to_string(),
            indexes_rebuilt: reindex_ok,
            orphans_purged,
            vacuum_succeeded: vacuum_ok,
            salvage_path: None,
            final_health_status: final_diag.status,
        })
    }

    /// Salvage database: dump surviving table definitions and records into a fresh clean database file.
    pub fn salvage_to(&self, target_path: &str) -> Result<RepairReport, StoreError> {
        self.sqlite_only("salvage")?;
        let clean_store = DatabaseStore::open(target_path)?;
        let full_schema = self.inspect_all()?;
        let mut total_recovered_rows = 0;

        for tbl in &full_schema.tables {
            // Re-create table schema in clean store
            let mut col_defs = Vec::new();
            for col in &tbl.columns {
                let pk_str = if col.pk { " PRIMARY KEY" } else { "" };
                let notnull_str = if col.notnull { " NOT NULL" } else { "" };
                col_defs.push(format!(
                    "\"{}\" {}{}{}",
                    col.name, col.data_type, pk_str, notnull_str
                ));
            }
            let ddl = format!(
                "CREATE TABLE IF NOT EXISTS \"{}\" ({});",
                tbl.name,
                col_defs.join(", ")
            );
            let _ = clean_store.execute(&ddl);

            // Copy rows row-by-row with native values and bound parameters, so BLOBs,
            // REALs and quotes survive (the display-oriented `query` turns BLOBs into hex text).
            if let Ok((columns, rows)) = self.query_raw(&format!("SELECT * FROM \"{}\";", tbl.name))
            {
                if columns.is_empty() {
                    continue;
                }
                let col_names: Vec<String> = columns.iter().map(|c| format!("\"{c}\"")).collect();
                let placeholders: Vec<String> =
                    (1..=columns.len()).map(|i| format!("?{i}")).collect();
                let ins = format!(
                    "INSERT OR IGNORE INTO \"{}\" ({}) VALUES ({});",
                    tbl.name,
                    col_names.join(", "),
                    placeholders.join(", ")
                );
                for row in &rows {
                    if let Ok(changed) = clean_store.execute_raw_params(&ins, row) {
                        total_recovered_rows += changed;
                    }
                }
            }
        }

        let final_diag = clean_store.diagnose()?;

        Ok(RepairReport {
            action_taken: format!(
                "salvage_dump (recovered {total_recovered_rows} rows to new file)"
            ),
            indexes_rebuilt: true,
            orphans_purged: 0,
            vacuum_succeeded: true,
            salvage_path: Some(target_path.to_string()),
            final_health_status: final_diag.status,
        })
    }
}

/// Convert a serde_json::Value to a rusqlite::types::Value.
pub fn json_to_sqlite_value(val: &serde_json::Value) -> rusqlite::types::Value {
    match val {
        serde_json::Value::Null => rusqlite::types::Value::Null,
        serde_json::Value::Bool(b) => rusqlite::types::Value::Integer(if *b { 1 } else { 0 }),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                rusqlite::types::Value::Integer(i)
            } else if let Some(f) = n.as_f64() {
                rusqlite::types::Value::Real(f)
            } else {
                rusqlite::types::Value::Text(n.to_string())
            }
        }
        serde_json::Value::String(s) => rusqlite::types::Value::Text(s.clone()),
        _ => rusqlite::types::Value::Text(val.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_update_cell_and_get_primary_key() -> Result<(), Box<dyn std::error::Error>> {
        let store = DatabaseStore::open_in_memory()?;
        store.execute(
            "CREATE TABLE users (id INTEGER PRIMARY KEY, username TEXT, balance REAL, active INTEGER);
             INSERT INTO users (id, username, balance, active) VALUES (1, 'alice', 100.50, 1);",
        )?;

        let pk = store.get_primary_key("users")?;
        assert_eq!(pk, Some("id".to_string()));

        let affected = store.update_cell(
            "users",
            "id",
            &serde_json::json!(1),
            "username",
            &serde_json::json!("alice_updated"),
        )?;
        assert_eq!(affected, 1);

        let qr = store.query("SELECT username FROM users WHERE id = 1;")?;
        assert_eq!(qr.rows.len(), 1);
        assert_eq!(
            qr.rows.first().and_then(|r| r.first()),
            Some(&serde_json::Value::String("alice_updated".to_string()))
        );

        Ok(())
    }

    #[test]
    fn test_text_embedding_properties() -> Result<(), Box<dyn std::error::Error>> {
        let v1 = generate_text_embedding("wireless bluetooth headphones", 128);
        assert_eq!(v1.len(), 128);

        // Unit length check: norm ~ 1.0
        let norm_sq: f32 = v1.iter().map(|&x| x * x).sum();
        assert!((norm_sq.sqrt() - 1.0).abs() < 1e-4);

        // Deterministic check
        let v1_again = generate_text_embedding("wireless bluetooth headphones", 128);
        assert_eq!(v1, v1_again);

        // Semantic proximity: "wireless headphone" should have high cosine similarity with "wireless bluetooth headphones"
        let v2 = generate_text_embedding("wireless headphone", 128);
        let sim = cosine_similarity(&v1, &v2);
        assert!(sim > 0.4);

        // Empty string gives zero vector
        let empty = generate_text_embedding("", 128);
        assert!(empty.iter().all(|&x| x == 0.0));

        Ok(())
    }
}
