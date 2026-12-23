//! Import a Microsoft Access database (`.mdb` / `.accdb`) into a new SQLite file.
//!
//! The source is only read. Tables, keys, indexes and enforced relationships are
//! recreated; saved queries and VBA source are kept as text in the hidden table
//! [`LEGACY_TABLE`], because neither can run here. Whatever does not carry over
//! exactly is listed in [`ImportReport::issues`].
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]

use crate::access_schema::{self as schema, ColumnPlan, Kind, TablePlan};
use crate::StoreError;
use jetdb::{CatalogEntry, ComplexValues, FileError, ObjectType, PageReader, TableRows, Value};
use rusqlite::types::Value as Sql;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Report, saved queries and VBA modules of an import: `(kind, name, content)`.
pub const LEGACY_TABLE: &str = "_dbcraft_access_import";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IssueLevel {
    /// Data could not be read or does not satisfy its own constraints.
    Error,
    /// Carried over in a changed form.
    Changed,
    /// Not imported.
    Skipped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportIssue {
    pub level: IssueLevel,
    /// Table, `Table.Column` or object name.
    pub object: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportedTable {
    pub name: String,
    pub rows: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkedTable {
    pub name: String,
    /// File or ODBC connection it points to, without any password.
    pub source: String,
    pub source_table: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportReport {
    pub source: String,
    pub target: String,
    pub access_format: String,
    pub tables: Vec<ImportedTable>,
    pub relationships: usize,
    pub indexes: usize,
    pub linked_tables: Vec<LinkedTable>,
    /// Names only; the text is in [`LEGACY_TABLE`].
    pub queries: Vec<String>,
    pub modules: Vec<String>,
    /// Not converted, listed so nothing goes missing unnoticed.
    pub forms: Vec<String>,
    pub reports: Vec<String>,
    pub macros: Vec<String>,
    pub issues: Vec<ImportIssue>,
}

impl ImportReport {
    pub(crate) fn issue(&mut self, level: IssueLevel, object: &str, message: impl Into<String>) {
        self.issues.push(ImportIssue {
            level,
            object: object.to_string(),
            message: message.into(),
        });
    }
}

/// A saved query or VBA module of an imported database.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegacyObject {
    /// `query` or `module`.
    pub kind: String,
    pub name: String,
    pub content: String,
}

pub(crate) fn access_err(e: FileError) -> StoreError {
    match e {
        FileError::PasswordRequired => {
            StoreError::InvalidInput("the Access file is protected: its password is needed".into())
        }
        FileError::InvalidPassword => {
            StoreError::InvalidInput("wrong password for the Access file".into())
        }
        other => StoreError::InvalidInput(format!("Access file: {other}")),
    }
}

/// Import `source` into the new SQLite file `target`, which must not exist yet.
/// On failure no target file is left behind.
pub fn import_access(
    source: &Path,
    target: &Path,
    password: Option<&str>,
) -> Result<ImportReport, StoreError> {
    if !source.is_file() {
        return Err(StoreError::NotFound(format!(
            "Access file '{}' does not exist",
            source.display()
        )));
    }
    let mut reader = PageReader::open_with_password(source, password).map_err(access_err)?;
    // `create_new` claims the name: an existing file is never touched, even in a race.
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)
        .map_err(|e| {
            StoreError::InvalidInput(format!("cannot create '{}': {e}", target.display()))
        })?;
    let mut report = ImportReport {
        source: source.display().to_string(),
        target: target.display().to_string(),
        access_format: reader.header().version.short_name().to_string(),
        ..Default::default()
    };
    match run(&mut reader, target, &mut report) {
        Ok(()) => Ok(report),
        Err(e) => {
            let _ = std::fs::remove_file(target);
            Err(e)
        }
    }
}

fn run(
    reader: &mut PageReader,
    target: &Path,
    report: &mut ImportReport,
) -> Result<(), StoreError> {
    let catalog = jetdb::read_catalog(reader).map_err(access_err)?;
    let plans = schema::plan(reader, &catalog, report)?;

    let mut conn = Connection::open(target)?;
    conn.execute_batch("PRAGMA foreign_keys = OFF;")?;
    let tx = conn.transaction()?;
    for plan in &plans {
        tx.execute_batch(&plan.create_sql())?;
        copy_table(reader, &catalog, &tx, plan, report)?;
        for sql in &plan.index_sql {
            tx.execute_batch(sql)?;
            report.indexes += 1;
        }
    }
    check_foreign_keys(&tx, report)?;

    report.linked_tables = crate::access_links::linked_tables(reader, report)?;
    let legacy = legacy_objects(reader, &catalog, report);
    tx.execute_batch(&format!(
        "CREATE TABLE {LEGACY_TABLE} (kind TEXT NOT NULL, name TEXT NOT NULL, content TEXT NOT NULL);"
    ))?;
    let insert = format!("INSERT INTO {LEGACY_TABLE} VALUES (?1, ?2, ?3);");
    for o in &legacy {
        tx.execute(&insert, [&o.kind, &o.name, &o.content])?;
    }
    let json = serde_json::to_string(report).map_err(|e| StoreError::Sqlite(e.to_string()))?;
    tx.execute(&insert, ["report", "report", &json])?;
    tx.commit()?;
    Ok(())
}

fn copy_table(
    reader: &mut PageReader,
    catalog: &[CatalogEntry],
    tx: &Connection,
    plan: &TablePlan,
    report: &mut ImportReport,
) -> Result<(), StoreError> {
    let mut insert = tx.prepare(&plan.insert_sql())?;
    let mut complex = HashMap::new();
    for (i, col) in plan.columns.iter().enumerate() {
        if matches!(col.kind, Kind::MultiValue | Kind::Attachment) {
            let def = &plan.def.columns[col.source];
            if let Some(c) =
                jetdb::read_complex_column(reader, catalog, &plan.def, def).map_err(access_err)?
            {
                complex.insert(i, c);
            }
        }
    }
    let calculated = jetdb::calculated_column_types_in(catalog, &plan.def);
    let mut rows = TableRows::new(&plan.def, &calculated);
    let mut count = 0;
    let mut files = vec![0usize; plan.columns.len()];
    while let Some(mut row) = rows.next_row(reader).map_err(access_err)? {
        let mut params: Vec<Sql> = Vec::with_capacity(plan.columns.len());
        for (i, col) in plan.columns.iter().enumerate() {
            let value = std::mem::replace(&mut row.values[col.source], Value::Null);
            let (Some(c), Value::Long(number)) = (complex.get(&i), &value) else {
                params.push(to_sql(value, col));
                continue;
            };
            match c.values(reader, *number).map_err(access_err)? {
                ComplexValues::MultiValue(values) if values.is_empty() => params.push(Sql::Null),
                ComplexValues::MultiValue(values) => {
                    params.push(Sql::Text(json_list(values, col)));
                }
                ComplexValues::Attachment(list) => {
                    params.push(Sql::Integer((*number).into()));
                    if let Some(child) = &col.child_table {
                        let sql =
                            format!("INSERT INTO {} VALUES (?1, ?2, ?3, ?4);", schema::qi(child));
                        for a in list {
                            let part = |v| to_sql(v, col);
                            tx.prepare_cached(&sql)?.execute([
                                Sql::Integer((*number).into()),
                                part(a.name),
                                part(a.file_type),
                                part(a.data),
                            ])?;
                            files[i] += 1;
                        }
                    }
                }
                _ => params.push(Sql::Null),
            }
        }
        insert
            .execute(rusqlite::params_from_iter(params))
            .map_err(|e| {
                StoreError::Sqlite(format!("table '{}', row {}: {e}", plan.name, count + 1))
            })?;
        count += 1;
    }
    if rows.skipped_rows() > 0 {
        report.issue(
            IssueLevel::Error,
            &plan.name,
            format!("{} damaged rows could not be read", rows.skipped_rows()),
        );
    } else if count != plan.def.num_rows as usize {
        report.issue(
            IssueLevel::Error,
            &plan.name,
            format!(
                "{count} rows read, but the Access file counts {}",
                plan.def.num_rows
            ),
        );
    }
    report.tables.push(ImportedTable {
        name: plan.name.clone(),
        rows: count,
    });
    for (col, n) in plan.columns.iter().zip(files) {
        if let Some(child) = &col.child_table {
            report.tables.push(ImportedTable {
                name: child.clone(),
                rows: n,
            });
        }
    }
    Ok(())
}

/// An Access value as SQLite stores it under the column plan.
fn to_sql(value: Value, col: &ColumnPlan) -> Sql {
    match value {
        Value::Null => Sql::Null,
        Value::Bool(b) => Sql::Integer(b.into()),
        Value::Byte(n) => Sql::Integer(n.into()),
        Value::Int(n) => Sql::Integer(n.into()),
        Value::Long(n) => Sql::Integer(n.into()),
        Value::BigInt(n) => Sql::Integer(n),
        // Through the shortest text, so 0.1 stays 0.1 and not 0.100000001490116.
        Value::Float(f) => Sql::Real(f.to_string().parse().unwrap_or_else(|_| f.into())),
        Value::Double(d) => Sql::Real(d),
        Value::Binary(b) => Sql::Blob(b),
        Value::Money(s) | Value::Numeric(s) => match s.parse::<f64>() {
            Ok(n) if col.kind != Kind::ExactDecimal => Sql::Real(n),
            _ => Sql::Text(s),
        },
        Value::Timestamp(t) => Sql::Text(jetdb::timestamp::format_timestamp(
            t,
            jetdb::timestamp::DEFAULT_DATETIME_FORMAT,
        )),
        Value::Text(s) | Value::Guid(s) | Value::DateTimeExtended(s) => Sql::Text(s),
        // A type a newer jetdb may add: keep it readable rather than drop it.
        other => Sql::Text(format!("{other:?}")),
    }
}

fn json_list(values: Vec<Value>, col: &ColumnPlan) -> String {
    let items: Vec<serde_json::Value> = values
        .into_iter()
        .map(|v| match to_sql(v, col) {
            Sql::Integer(n) => n.into(),
            Sql::Real(r) => r.into(),
            Sql::Text(s) => s.into(),
            Sql::Null | Sql::Blob(_) => serde_json::Value::Null,
        })
        .collect();
    serde_json::Value::Array(items).to_string()
}

fn check_foreign_keys(tx: &Connection, report: &mut ImportReport) -> Result<(), StoreError> {
    let mut stmt = tx.prepare(
        "SELECT \"table\", \"parent\", COUNT(*) FROM pragma_foreign_key_check GROUP BY 1, 2;",
    )?;
    let broken = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    for (table, parent, n) in broken {
        report.issue(
            IssueLevel::Error,
            &table,
            format!("{n} rows refer to a missing row in '{parent}'"),
        );
    }
    Ok(())
}

/// Saved queries and VBA source; names of forms, reports and macros go to the report.
fn legacy_objects(
    reader: &mut PageReader,
    catalog: &[CatalogEntry],
    report: &mut ImportReport,
) -> Vec<LegacyObject> {
    let names = |kind: ObjectType| -> Vec<String> {
        catalog
            .iter()
            .filter(|e| e.object_type == kind && !e.is_system())
            .map(|e| e.name.clone())
            .collect()
    };
    report.forms = names(ObjectType::Form);
    report.reports = names(ObjectType::Report);
    report.macros = names(ObjectType::Macro);

    let mut out = Vec::new();
    match jetdb::read_queries_in(reader, catalog) {
        // "~" marks the row sources Access keeps for its forms.
        Ok(queries) => {
            for q in queries.iter().filter(|q| !q.name.starts_with('~')) {
                if q.incomplete {
                    report.issue(
                        IssueLevel::Error,
                        &q.name,
                        "the saved query may be incomplete: parts of it could not be read",
                    );
                }
                report.queries.push(q.name.clone());
                out.push(LegacyObject {
                    kind: "query".into(),
                    name: q.name.clone(),
                    content: jetdb::query_to_sql(q),
                });
            }
        }
        Err(e) => report.issue(
            IssueLevel::Error,
            "saved queries",
            format!("could not be read: {e}"),
        ),
    }
    match jetdb::read_vba_project(reader) {
        Ok(project) => {
            for m in project.modules {
                report.modules.push(m.name.clone());
                out.push(LegacyObject {
                    kind: "module".into(),
                    name: m.name,
                    content: m.source,
                });
            }
        }
        // A file never opened in Access itself has no storage for VBA.
        Err(FileError::TableNotFound { .. }) => {}
        Err(FileError::InvalidVbaProject { .. }) => report.issue(
            IssueLevel::Skipped,
            "VBA modules",
            "no readable source; an .accde or .mde file holds only compiled code",
        ),
        Err(e) => {
            let modules: HashSet<_> = names(ObjectType::Module).into_iter().collect();
            if !modules.is_empty() {
                report.issue(
                    IssueLevel::Error,
                    "VBA modules",
                    format!("could not be read: {e}"),
                );
            }
        }
    }
    out
}

impl crate::DatabaseStore {
    /// Report and legacy objects, if this database came from [`import_access`].
    pub fn access_import(&self) -> Result<Option<(ImportReport, Vec<LegacyObject>)>, StoreError> {
        if self.postgres().is_some() {
            return Ok(None);
        }
        let conn = self.sqlite()?;
        let exists: bool = conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1);",
            [LEGACY_TABLE],
            |r| r.get(0),
        )?;
        if !exists {
            return Ok(None);
        }
        let mut stmt = conn.prepare(&format!(
            "SELECT kind, name, content FROM {LEGACY_TABLE} ORDER BY kind, name;"
        ))?;
        let all = stmt
            .query_map([], |r| {
                Ok(LegacyObject {
                    kind: r.get(0)?,
                    name: r.get(1)?,
                    content: r.get(2)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let (reports, objects): (Vec<_>, Vec<_>) =
            all.into_iter().partition(|o| o.kind == "report");
        let report = reports
            .first()
            .and_then(|r| serde_json::from_str(&r.content).ok())
            .ok_or_else(|| StoreError::Sqlite("the Access import report is unreadable".into()))?;
        Ok(Some((report, objects)))
    }
}
