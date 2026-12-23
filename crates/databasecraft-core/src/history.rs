//! Version history of Dolt-family servers (Doltgres): commits, branches, differences,
//! who last changed each cell, and tables as they were.
//!
//! Everything here reads, except [`commit`] and [`switch_branch`], which only the
//! desktop app calls, after asking.

use crate::error::DatabaseCraftError;
use databasecraft_store::{DatabaseStore, QueryResult};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};

pub const DEFAULT_LIMIT: usize = 100;
pub const MAX_LIMIT: usize = 1000;
/// Dolt's name for the state that is not committed yet.
pub const WORKING: &str = "WORKING";

/// One question to the history.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum HistoryQuery {
    /// Branches, the current one, and what is not committed yet.
    Branches,
    /// Commits of `at` (default: the current branch), newest first.
    Log {
        #[serde(default)]
        at: Option<String>,
        /// Only commits that changed this table.
        #[serde(default)]
        table: Option<String>,
        #[serde(default)]
        limit: Option<usize>,
    },
    /// Without `table`: the changed tables with counts. With it: the changed rows.
    /// Default is the uncommitted changes (`HEAD` to `WORKING`).
    Diff {
        #[serde(default)]
        from: Option<String>,
        #[serde(default)]
        to: Option<String>,
        #[serde(default)]
        table: Option<String>,
        #[serde(default)]
        limit: Option<usize>,
        #[serde(default)]
        offset: Option<usize>,
    },
    /// Every change of one row, and who last changed each of its cells.
    Row {
        table: String,
        /// Primary key: column name to value.
        key: Map<String, Value>,
    },
    /// The table as it was at a commit, branch or date.
    AsOf {
        table: String,
        at: String,
        #[serde(default)]
        limit: Option<usize>,
        #[serde(default)]
        offset: Option<usize>,
    },
}

type Res<T> = Result<T, DatabaseCraftError>;

fn invalid<T>(message: impl Into<String>) -> Res<T> {
    Err(DatabaseCraftError::InvalidInput(message.into()))
}

fn qi(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn lit(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// A commit hash, branch or tag, with `~n` / `^` steps. Never starts with `-`, which
/// Dolt's functions would read as an option.
fn revision(at: &str) -> Res<&str> {
    let at = at.trim();
    let ok = |c: char| c.is_alphanumeric() || "_./-~^".contains(c);
    if at.is_empty() || at.starts_with('-') || !at.chars().all(ok) {
        return invalid(format!("'{at}' is not a commit, branch or tag"));
    }
    Ok(at)
}

/// `2026-12-23` (the end of that day), or with `HH:MM` or `HH:MM:SS`.
fn date(at: &str) -> Option<String> {
    let at = at.trim();
    let (day, time) = at.split_once([' ', 'T']).unwrap_or((at, "23:59:59.999"));
    let digits = |s: &str, pattern: &str| {
        s.len() == pattern.len()
            && s.chars().zip(pattern.chars()).all(|(c, p)| {
                if p == '0' {
                    c.is_ascii_digit()
                } else {
                    c == p
                }
            })
    };
    let time_ok = ["00:00", "00:00:00", "00:00:00.000"]
        .iter()
        .any(|p| digits(time, p));
    (digits(day, "0000-00-00") && time_ok).then(|| format!("{day} {time}"))
}

/// `AS OF` operand: a date or a revision.
fn as_of(at: &str) -> Res<String> {
    match date(at) {
        Some(d) => Ok(format!("TIMESTAMP {}", lit(&d))),
        None => Ok(lit(revision(at)?)),
    }
}

fn short(table: &str) -> &str {
    table.strip_prefix("public.").unwrap_or(table)
}

/// `limit` rows asked for; one more is fetched to know whether there are others.
fn page(limit: Option<usize>, offset: Option<usize>) -> (usize, String) {
    let limit = limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    let sql = format!(" LIMIT {} OFFSET {}", limit + 1, offset.unwrap_or(0));
    (limit, sql)
}

fn need_dolt(store: &DatabaseStore) -> Res<()> {
    let info = store.engine_info()?;
    if info["dolt_version"].is_string() {
        return Ok(());
    }
    invalid(format!(
        "this database ({}) keeps no version history; that needs a Doltgres server",
        info["engine"].as_str().unwrap_or("unknown")
    ))
}

/// Rows as objects. Not for results with user columns: names can repeat there.
fn objects(r: QueryResult) -> Vec<Value> {
    let QueryResult { columns, rows, .. } = r;
    rows.into_iter()
        .map(|row| Value::Object(columns.iter().cloned().zip(row).collect()))
        .collect()
}

pub fn run(store: &DatabaseStore, query: HistoryQuery) -> Res<Value> {
    need_dolt(store)?;
    match query {
        HistoryQuery::Branches => branches(store),
        HistoryQuery::Log { at, table, limit } => log(store, at, table, limit),
        HistoryQuery::Diff {
            from,
            to,
            table,
            limit,
            offset,
        } => {
            let from = from.unwrap_or_else(|| "HEAD".into());
            let to = to.unwrap_or_else(|| WORKING.into());
            let (from, to) = (revision(&from)?, revision(&to)?);
            match table {
                None => changed_tables(store, from, to),
                Some(t) => changed_rows(store, from, to, &t, limit, offset),
            }
        }
        HistoryQuery::Row { table, key } => row_history(store, &table, &key),
        HistoryQuery::AsOf {
            table,
            at,
            limit,
            offset,
        } => {
            let (limit, paging) = page(limit, offset);
            let mut r = store.query(&format!(
                "SELECT * FROM {} AS OF {}{paging}",
                qi(short(&table)),
                as_of(&at)?
            ))?;
            let has_more = r.rows.len() > limit;
            r.rows.truncate(limit);
            Ok(json!({
                "success": true, "table": table, "at": at, "columns": r.columns,
                "rows": r.rows, "has_more": has_more,
            }))
        }
    }
}

fn current_branch(store: &DatabaseStore) -> Res<Value> {
    let r = store.query("SELECT active_branch()")?;
    Ok(r.rows
        .first()
        .and_then(|r| r.first())
        .cloned()
        .unwrap_or(Value::Null))
}

fn branches(store: &DatabaseStore) -> Res<Value> {
    let list = store.query(
        "SELECT name, hash, latest_author, latest_commit_date, latest_commit_message, dirty \
         FROM dolt_branches ORDER BY name",
    )?;
    let status = store.query("SELECT table_name, status FROM dolt_status")?;
    // A table can be listed twice: staged and changed again.
    let mut seen = HashSet::new();
    let uncommitted: Vec<Value> = objects(status)
        .into_iter()
        .map(|s| {
            let table = short(s["table_name"].as_str().unwrap_or("")).to_string();
            json!({ "table": table, "status": s["status"] })
        })
        .filter(|s| seen.insert(s["table"].clone().to_string()))
        .collect();
    Ok(json!({
        "success": true,
        "current": current_branch(store)?,
        "branches": objects(list),
        "uncommitted": uncommitted,
    }))
}

const LOG_COLUMNS: &str = "commit_hash, author, author_email, date, message, parents, refs";

fn commit_json(c: &Value) -> Value {
    let parents: Vec<&str> = c["parents"]
        .as_str()
        .unwrap_or("")
        .split(", ")
        .filter(|p| !p.is_empty())
        .collect();
    json!({
        "hash": c["commit_hash"], "author": c["author"], "email": c["author_email"],
        "date": c["date"], "message": c["message"], "parents": parents, "refs": c["refs"],
    })
}

fn log(
    store: &DatabaseStore,
    at: Option<String>,
    table: Option<String>,
    limit: Option<usize>,
) -> Res<Value> {
    let at = at.unwrap_or_else(|| "HEAD".into());
    let (limit, paging) = page(limit, None);
    let filter = table.map_or(String::new(), |t| {
        format!(
            " WHERE commit_hash IN (SELECT commit_hash FROM dolt_diff WHERE table_name = {})",
            lit(&format!("public.{}", short(&t)))
        )
    });
    let r = store.query(&format!(
        "SELECT {LOG_COLUMNS} FROM dolt_log({}, '--parents'){filter} ORDER BY commit_order DESC{paging}",
        lit(revision(&at)?)
    ))?;
    let mut commits: Vec<Value> = objects(r).iter().map(commit_json).collect();
    let has_more = commits.len() > limit;
    commits.truncate(limit);
    Ok(json!({ "success": true, "at": at, "commits": commits, "has_more": has_more }))
}

fn changed_tables(store: &DatabaseStore, from: &str, to: &str) -> Res<Value> {
    let args = format!("({}, {})", lit(from), lit(to));
    let summary = store.query(&format!("SELECT * FROM dolt_diff_summary{args}"))?;
    let stat = store.query(&format!("SELECT * FROM dolt_diff_stat{args}"))?;
    let stats: HashMap<String, Value> = objects(stat)
        .into_iter()
        .map(|s| (s["table_name"].as_str().unwrap_or("").to_string(), s))
        .collect();
    let tables: Vec<Value> = objects(summary)
        .into_iter()
        .map(|t| {
            let name = |k: &str| t[k].as_str().filter(|n| !n.is_empty());
            let full = name("to_table_name")
                .or(name("from_table_name"))
                .unwrap_or("");
            let count = |k: &str| {
                stats
                    .get(full)
                    .map_or(json!(0), |s| s[k].as_i64().unwrap_or(0).into())
            };
            json!({
                "table": short(full), "change": t["diff_type"],
                "schema_change": t["schema_change"],
                "rows_added": count("rows_added"), "rows_deleted": count("rows_deleted"),
                "rows_modified": count("rows_modified"),
            })
        })
        .collect();
    Ok(json!({ "success": true, "from": from, "to": to, "tables": tables }))
}

/// One row of a `dolt_diff` result.
struct Change {
    kind: String,
    commit: String,
    before: Map<String, Value>,
    after: Map<String, Value>,
}

/// `dolt_diff` answers with `to_<col>..., to_commit, to_commit_date, from_<col>...,
/// from_commit, from_commit_date, diff_type`. Read by position, because a user column
/// called `commit` gives a second `to_commit`.
fn changes(r: QueryResult) -> Vec<Change> {
    let split = r
        .columns
        .iter()
        .take_while(|c| c.starts_with("to_"))
        .count();
    let end = r.columns.len().saturating_sub(1);
    let side = |row: &[Value], range: std::ops::Range<usize>, prefix: &str| {
        range
            .filter_map(|i| {
                let name = r.columns[i].strip_prefix(prefix)?;
                Some((name.to_string(), row[i].clone()))
            })
            .collect::<Map<String, Value>>()
    };
    let (to_end, from_end) = (split.saturating_sub(2), end.saturating_sub(2));
    r.rows
        .iter()
        .map(|row| Change {
            kind: row[end].as_str().unwrap_or("").to_string(),
            commit: row[to_end].as_str().unwrap_or("").to_string(),
            after: side(row, 0..to_end, "to_"),
            before: side(row, split..from_end.max(split), "from_"),
        })
        .collect()
}

impl Change {
    /// Cells that differ; for added and removed rows, every cell with a value.
    fn cells(&self) -> Vec<Value> {
        let mut names: Vec<&String> = self.after.keys().collect();
        names.extend(self.before.keys().filter(|k| !self.after.contains_key(*k)));
        names
            .into_iter()
            .filter_map(|n| {
                let (from, to) = (self.old(n), self.new_value(n));
                (from != to).then(|| json!({ "column": n, "from": from, "to": to }))
            })
            .collect()
    }

    fn old(&self, column: &str) -> Value {
        self.before.get(column).cloned().unwrap_or(Value::Null)
    }

    fn new_value(&self, column: &str) -> Value {
        self.after.get(column).cloned().unwrap_or(Value::Null)
    }
}

fn primary_key(store: &DatabaseStore, table: &str) -> Vec<String> {
    // A table that exists only in the past has no schema now: rows then show no key.
    store.table_schema(table).map_or(Vec::new(), |s| {
        s.columns
            .into_iter()
            .filter(|c| c.pk)
            .map(|c| c.name)
            .collect()
    })
}

fn changed_rows(
    store: &DatabaseStore,
    from: &str,
    to: &str,
    table: &str,
    limit: Option<usize>,
    offset: Option<usize>,
) -> Res<Value> {
    let table = short(table);
    let (limit, paging) = page(limit, offset);
    let r = store.query(&format!(
        "SELECT * FROM dolt_diff({}, {}, {}){paging}",
        lit(from),
        lit(to),
        lit(table)
    ))?;
    let mut found = changes(r);
    let has_more = found.len() > limit;
    found.truncate(limit);
    let pk = primary_key(store, table);
    let rows: Vec<Value> = found
        .iter()
        .map(|c| {
            let side = if c.kind == "removed" {
                &c.before
            } else {
                &c.after
            };
            let key: Map<String, Value> = pk
                .iter()
                .filter_map(|k| Some((k.clone(), side.get(k)?.clone())))
                .collect();
            json!({ "change": c.kind, "key": key, "cells": c.cells() })
        })
        .collect();
    Ok(json!({
        "success": true, "from": from, "to": to, "table": table,
        "rows": rows, "has_more": has_more,
    }))
}

fn row_history(store: &DatabaseStore, table: &str, key: &Map<String, Value>) -> Res<Value> {
    let table = short(table);
    let pk = primary_key(store, table);
    if pk.is_empty() {
        return invalid(format!(
            "'{table}' does not exist or has no primary key, so its rows cannot be followed"
        ));
    }
    if key.len() != pk.len() || !pk.iter().all(|k| key.contains_key(k)) {
        return invalid(format!("the key of '{table}' is: {}", pk.join(", ")));
    }
    let matches = |prefix: &str| {
        pk.iter()
            .map(|k| {
                let value = match &key[k] {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                format!("{} = {}", qi(&format!("{prefix}{k}")), lit(&value))
            })
            .collect::<Vec<_>>()
            .join(" AND ")
    };
    let mut found = changes(store.query(&format!(
        "SELECT * FROM {} WHERE ({}) OR ({})",
        qi(&format!("dolt_diff_{table}")),
        matches("to_"),
        matches("from_")
    ))?);

    let hashes: Vec<String> = found.iter().map(|c| lit(&c.commit)).collect();
    let mut commits = HashMap::new();
    let mut order = HashMap::new();
    if !hashes.is_empty() {
        let r = store.query(&format!(
            "SELECT {LOG_COLUMNS}, commit_order FROM dolt_log('HEAD', '--parents') WHERE commit_hash IN ({})",
            hashes.join(", ")
        ))?;
        for c in objects(r) {
            let hash = c["commit_hash"].as_str().unwrap_or("").to_string();
            order.insert(hash.clone(), c["commit_order"].as_i64().unwrap_or(0));
            commits.insert(hash, commit_json(&c));
        }
    }
    // Newest first; what is not in the log is not committed yet.
    found.sort_by_key(|c| std::cmp::Reverse(order.get(&c.commit).copied().unwrap_or(i64::MAX)));
    let is_merge = |c: &Change| {
        commits
            .get(&c.commit)
            .is_some_and(|m| m["parents"].as_array().is_some_and(|p| p.len() > 1))
    };
    let commit_of = |c: &Change| commits.get(&c.commit).cloned().unwrap_or(Value::Null);

    let exists = found.first().is_some_and(|c| c.kind != "removed");
    let mut cells = Vec::new();
    if let Some(latest) = found.first().filter(|_| exists) {
        // Changes before the row was last created belong to an earlier row.
        let born = found
            .iter()
            .position(|c| c.kind == "added" && !is_merge(c))
            .map_or(found.len(), |i| i + 1);
        for (column, value) in &latest.after {
            let mut setters = found[..born].iter().filter(|c| {
                c.kind != "removed"
                    && c.new_value(column) == *value
                    && (c.kind == "added" || c.old(column) != *value)
            });
            // A merge repeats what the merged branch did: name the original change.
            let first = setters.next();
            let setter = match first {
                Some(c) if is_merge(c) => setters.find(|c| !is_merge(c)).or(first),
                other => other,
            };
            cells.push(json!({
                "column": column, "value": value,
                "commit": setter.map_or(Value::Null, commit_of),
            }));
        }
    }
    let history: Vec<Value> = found
        .iter()
        .map(|c| json!({ "change": c.kind, "commit": commit_of(c), "cells": c.cells() }))
        .collect();
    Ok(json!({
        "success": true, "table": table, "key": key, "exists": exists,
        "cells": cells, "history": history,
    }))
}

/// Commits of the last 24 hours that changed `table`, newest first (at most 20);
/// empty for databases without history.
pub fn commits_of_last_day(store: &DatabaseStore, table: &str) -> Res<Vec<Value>> {
    if need_dolt(store).is_err() {
        return Ok(Vec::new());
    }
    let r = store.query(&format!(
        "SELECT {LOG_COLUMNS} FROM dolt_log('HEAD', '--parents') WHERE date > now() - interval '24 hours' \
         AND commit_hash IN (SELECT commit_hash FROM dolt_diff WHERE table_name = {}) \
         ORDER BY commit_order DESC LIMIT 20",
        lit(&format!("public.{table}"))
    ))?;
    Ok(objects(r).iter().map(commit_json).collect())
}

/// Commit everything that is not committed yet; returns the new commit's hash.
pub fn commit(store: &DatabaseStore, message: &str) -> Res<String> {
    need_dolt(store)?;
    let message = message.trim();
    if message.is_empty() {
        return invalid("a commit needs a message");
    }
    let r = store.query(&format!("SELECT dolt_commit('-A', '-m', {})", lit(message)))?;
    match r.rows.first().and_then(|r| r.first()) {
        Some(Value::String(hash)) => Ok(hash.clone()),
        other => invalid(format!("unexpected answer to the commit: {other:?}")),
    }
}

/// Make `branch` the current one for this connection. Only for names in the branch
/// list: given a table name instead, `dolt_checkout` would throw away its changes.
pub fn switch_branch(store: &DatabaseStore, branch: &str) -> Res<()> {
    need_dolt(store)?;
    let known = store.query("SELECT name FROM dolt_branches")?;
    if branch.starts_with('-') || !known.rows.iter().any(|r| r[0] == *branch) {
        return invalid(format!("no branch named '{branch}'"));
    }
    store.query(&format!("SELECT dolt_checkout({})", lit(branch)))?;
    if current_branch(store)? != *branch {
        return invalid(format!("the server did not switch to '{branch}'"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn revisions_and_dates() {
        for ok in [
            "HEAD~1",
            "main",
            "feature/x-1",
            "uvsf28p14lqhm15g",
            "WORKING",
        ] {
            assert!(revision(ok).is_ok(), "{ok}");
        }
        for bad in ["", "-A", "x' OR '1", "a b", "x;y"] {
            assert!(revision(bad).is_err(), "{bad}");
        }
        assert_eq!(
            date("2026-12-23").as_deref(),
            Some("2026-12-23 23:59:59.999")
        );
        assert_eq!(
            date("2026-12-23T08:15").as_deref(),
            Some("2026-12-23 08:15")
        );
        assert_eq!(date("2026-12-23 8:15"), None);
        assert_eq!(date("2026-12"), None);
    }

    #[test]
    fn a_user_column_called_commit_is_not_confused_with_dolts() {
        let columns = [
            "to_id",
            "to_commit",
            "to_commit",
            "to_commit_date",
            "from_id",
            "from_commit",
            "from_commit",
            "from_commit_date",
            "diff_type",
        ];
        let r = QueryResult {
            columns: columns.map(String::from).to_vec(),
            rows: vec![vec![
                json!(1),
                json!("new"),
                json!("HEAD"),
                json!("d2"),
                json!(1),
                json!("old"),
                json!("HEAD~1"),
                json!("d1"),
                json!("modified"),
            ]],
            row_count: 1,
        };
        let found = changes(r);
        assert_eq!(found[0].commit, "HEAD");
        assert_eq!(
            found[0].cells(),
            [json!({ "column": "commit", "from": "old", "to": "new" })]
        );
    }
}
