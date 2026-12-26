//! Salvage: copy everything readable into a new file, and name whatever could not be copied.

use crate::{DatabaseStore, RepairReport, StoreError};
use rusqlite::types::ToSqlOutput;
use rusqlite::{params_from_iter, Connection};
use std::collections::HashMap;
use std::path::Path;

struct SchemaObject {
    kind: String,
    name: String,
    sql: String,
}

fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

impl DatabaseStore {
    /// Copy tables, rows, indexes, views and triggers into a new database file. Whatever
    /// cannot be copied is listed in `losses`, and the status is then `INCOMPLETE`.
    /// Never writes into a file that exists.
    pub fn salvage_to(&self, target_path: &str) -> Result<RepairReport, StoreError> {
        self.sqlite_only("salvage")?;
        // Creating the file here means only a file of our own is written or removed below.
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(target_path)
            .map_err(|e| {
                StoreError::InvalidInput(format!("cannot create a new file '{target_path}': {e}"))
            })?;
        let copied = self
            .sqlite()
            .and_then(|src| copy_all(&src, Path::new(target_path)));
        let (rows, losses) = match copied {
            Ok(done) => done,
            Err(e) => {
                let _ = std::fs::remove_file(target_path);
                return Err(e);
            }
        };
        let status = DatabaseStore::open_existing(target_path)?
            .diagnose()?
            .status;
        Ok(RepairReport {
            action_taken: format!("salvage_dump (recovered {rows} rows to new file)"),
            indexes_rebuilt: true,
            orphans_purged: 0,
            vacuum_succeeded: true,
            salvage_path: Some(target_path.to_string()),
            final_health_status: if losses.is_empty() || status == "CORRUPTED" {
                status
            } else {
                "INCOMPLETE".to_string()
            },
            losses,
        })
    }
}

fn copy_all(src: &Connection, target: &Path) -> Result<(usize, Vec<String>), StoreError> {
    let dst = Connection::open(target)?;
    // Rows that break a rule are still the user's rows; the check afterwards reports them.
    dst.execute_batch("PRAGMA foreign_keys = OFF; PRAGMA ignore_check_constraints = ON;")?;
    for pragma in ["user_version", "application_id"] {
        let value: i64 = src.pragma_query_value(None, pragma, |r| r.get(0))?;
        dst.pragma_update(None, pragma, value)?;
    }

    let mut stmt = src.prepare(
        "SELECT type, name, sql FROM sqlite_master
         WHERE sql IS NOT NULL AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\' ORDER BY rowid",
    )?;
    let objects = stmt
        .query_map([], |r| {
            Ok(SchemaObject {
                kind: r.get(0)?,
                name: r.get(1)?,
                sql: r.get(2)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    // table | virtual | shadow (belongs to a virtual table), and whether it has no rowid.
    let mut stmt =
        src.prepare("SELECT name, type, wr FROM pragma_table_list WHERE schema = 'main'")?;
    let kinds = stmt
        .query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?
        .collect::<Result<HashMap<String, (String, bool)>, _>>()?;
    let kind_of = |name: &str| kinds.get(name).map_or("table", |k| k.0.as_str());

    let mut losses = page_damage(src);
    let mut total = 0;
    dst.execute_batch("BEGIN")?;

    let mut missing = Vec::new();
    for t in objects.iter().filter(|o| o.kind == "table") {
        if kind_of(&t.name) == "shadow" {
            continue; // created together with its virtual table
        }
        if let Err(e) = dst.execute_batch(&t.sql) {
            losses.push(format!("table '{}': not created: {e}", t.name));
            missing.push(t.name.as_str());
        }
    }
    for t in objects.iter().filter(|o| o.kind == "table") {
        let kind = kind_of(&t.name);
        if kind == "virtual" || missing.contains(&t.name.as_str()) {
            continue; // the rows of a virtual table live in its shadow tables
        }
        let no_rowid = kinds.get(&t.name).is_some_and(|k| k.1);
        let shadow = kind == "shadow";
        let (rows, problems) = copy_rows(src, &dst, &t.name, shadow, no_rowid);
        if !shadow {
            total += rows;
        }
        losses.extend(problems);
    }
    // Next numbers of AUTOINCREMENT tables, so that numbers of deleted rows stay unused.
    let has_sequence = |c: &Connection| c.prepare("SELECT 1 FROM sqlite_sequence").is_ok();
    if has_sequence(src) && has_sequence(&dst) {
        losses.extend(copy_rows(src, &dst, "sqlite_sequence", true, false).1);
    }
    // After the rows: triggers must not fire, and an index that fails must not cost rows.
    for kind in ["index", "view", "trigger"] {
        for o in objects.iter().filter(|o| o.kind == kind) {
            if let Err(e) = dst.execute_batch(&o.sql) {
                losses.push(format!("{kind} '{}': not created: {e}", o.name));
            }
        }
    }
    dst.execute_batch("COMMIT")?;
    Ok((total, losses))
}

/// Damage in the source that can hide rows without any error while reading. Rows are read from
/// the tables themselves, so an index that does not match its table costs nothing.
fn page_damage(src: &Connection) -> Vec<String> {
    let found = src
        .prepare("PRAGMA integrity_check(100000)")
        .and_then(|mut stmt| {
            stmt.query_map([], |r| r.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()
        });
    let messages = match found {
        Ok(messages) => messages.join("\n"),
        Err(e) => e.to_string(),
    };
    const NO_LOSS: [&str; 8] = [
        "missing from index",
        "wrong # of entries in index",
        "non-unique entry in index",
        "values differ from index",
        "imprecise floating-point",
        " value in ",
        "CHECK constraint failed",
        "inverted index",
    ];
    let damage: Vec<&str> = messages
        .lines()
        .filter(|m| *m != "ok" && !m.starts_with("***") && !m.is_empty())
        .filter(|m| !NO_LOSS.iter().any(|known| m.contains(known)))
        .collect();
    let mut out: Vec<String> = damage
        .iter()
        .take(5)
        .map(|m| format!("the source file is damaged, rows may be missing: {m}"))
        .collect();
    if damage.len() > 5 {
        out.push(format!("... and {} more damaged places", damage.len() - 5));
    }
    out
}

/// Copy the rows of one table byte for byte, as far as they can be read. `replace` empties
/// the target first (tables that SQLite fills on creation).
fn copy_rows(
    src: &Connection,
    dst: &Connection,
    table: &str,
    replace: bool,
    no_rowid: bool,
) -> (usize, Vec<String>) {
    let mut copied = 0;
    let mut problems = Vec::new();
    if let Err(e) = try_copy_rows(
        src,
        dst,
        table,
        replace,
        no_rowid,
        &mut copied,
        &mut problems,
    ) {
        problems.push(format!(
            "table '{table}': reading stopped after {copied} rows: {e}"
        ));
    }
    (copied, problems)
}

fn try_copy_rows(
    src: &Connection,
    dst: &Connection,
    table: &str,
    replace: bool,
    no_rowid: bool,
    copied: &mut usize,
    problems: &mut Vec<String>,
) -> Result<(), StoreError> {
    // Without generated columns, which cannot be inserted.
    let mut stmt =
        src.prepare("SELECT name, type, pk FROM pragma_table_xinfo(?1) WHERE hidden = 0")?;
    let columns = stmt
        .query_map([table], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<Vec<(String, String, i64)>, _>>()?;
    let mut names: Vec<String> = columns.iter().map(|c| quoted(&c.0)).collect();
    let key: Vec<_> = columns.iter().filter(|c| c.2 > 0).collect();
    let rowid_is_a_column = matches!(key[..], [k] if k.1.eq_ignore_ascii_case("INTEGER"))
        || columns.iter().any(|c| c.0.eq_ignore_ascii_case("rowid"));
    if !replace && !no_rowid && !rowid_is_a_column {
        names.push("rowid".to_string()); // search indexes may refer to it
    }

    let name = quoted(table);
    if replace {
        dst.execute(&format!("DELETE FROM {name}"), [])?;
    }
    // OR ABORT: a conflict clause of the table may not drop a row unseen or end the transaction.
    // NOT INDEXED: a stale index would hide rows that the table still has.
    let marks = vec!["?"; names.len()].join(", ");
    let names = names.join(", ");
    let mut insert = dst.prepare(&format!(
        "INSERT OR ABORT INTO {name} ({names}) VALUES ({marks})"
    ))?;
    let mut select = src.prepare(&format!("SELECT {names} FROM {name} NOT INDEXED"))?;
    let width = select.column_count();
    let mut refused = 0;
    let mut first_refusal = String::new();
    let mut rows = select.query([])?;
    let read = loop {
        let row = match rows.next() {
            Ok(Some(row)) => row,
            Ok(None) => break Ok(()),
            Err(e) => break Err(e.into()),
        };
        let values = (0..width)
            .map(|i| row.get_ref(i).map(ToSqlOutput::Borrowed))
            .collect::<Result<Vec<_>, _>>()?;
        match insert.execute(params_from_iter(values)) {
            Ok(_) => *copied += 1,
            Err(e) => {
                if refused == 0 {
                    first_refusal = e.to_string();
                }
                refused += 1;
            }
        }
    };
    if refused > 0 {
        problems.push(format!(
            "table '{table}': {refused} rows not copied: {first_refusal}"
        ));
    }
    read
}
