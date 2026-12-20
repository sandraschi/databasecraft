//! Full-text search over the tables a database already has.
//!
//! Every table can be searched without setup: its text columns are scanned, and a row
//! matches when every word of the query appears in one of them (case-insensitive for
//! ASCII letters on SQLite, for all letters on Postgres). On SQLite, [`index`] builds an
//! FTS5 index that mirrors a table's text columns and is kept current by triggers;
//! searches then use it, ranked by BM25 with highlighted snippets, and accents are
//! ignored ("muller" finds "Müller").

use crate::error::DatabaseCraftError;
use databasecraft_store::{DatabaseStore, SqlDialect, TableSchema};
use serde_json::{json, Map, Value};

/// Prefix of index tables; `list_tables` hides `_dbcraft_` tables.
const PREFIX: &str = "_dbcraft_fts_";
pub const DEFAULT_LIMIT: usize = 20;
pub const MAX_LIMIT: usize = 500;

fn qi(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn index_name(table: &str) -> String {
    format!("{PREFIX}{table}")
}

fn is_text(data_type: &str) -> bool {
    let t = data_type.to_ascii_uppercase();
    t.is_empty() || t.contains("CHAR") || t.contains("TEXT") || t.contains("CLOB")
}

fn text_columns(schema: &TableSchema) -> Vec<String> {
    schema
        .columns
        .iter()
        .filter(|c| is_text(&c.data_type))
        .map(|c| c.name.clone())
        .collect()
}

/// A table the database really has (any name, quoted when used).
fn existing_table(store: &DatabaseStore, table: &str) -> Result<String, DatabaseCraftError> {
    let tables = store.list_tables()?;
    tables
        .into_iter()
        .find(|t| t == table)
        .ok_or_else(|| DatabaseCraftError::InvalidInput(format!("no table named '{table}'")))
}

/// Words of the query; a trailing `*` on a word asks for a prefix match.
fn words(query: &str) -> Vec<String> {
    query
        .split(|c: char| !(c.is_alphanumeric() || c == '*' || c == '_'))
        .map(|w| w.trim_matches('*').to_string() + if w.ends_with('*') { "*" } else { "" })
        .filter(|w| !w.trim_end_matches('*').is_empty())
        .collect()
}

/// FTS5 query from plain words: each quoted, all required.
fn fts_query(words: &[String]) -> String {
    words
        .iter()
        .map(|w| match w.strip_suffix('*') {
            Some(stem) => format!("\"{}\"*", stem.replace('"', "")),
            None => format!("\"{}\"", w.replace('"', "")),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether an FTS index exists for `table` (SQLite only).
pub fn is_indexed(store: &DatabaseStore, table: &str) -> bool {
    store.dialect() == SqlDialect::Sqlite
        && store
            .query_params(
                "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1",
                &[json!(index_name(table))],
            )
            .map(|r| r.row_count > 0)
            .unwrap_or(false)
}

/// The integer key FTS rows point at: the INTEGER PRIMARY KEY column, else `rowid`.
fn rowid_column(store: &DatabaseStore, schema: &TableSchema) -> Result<String, DatabaseCraftError> {
    let pks: Vec<_> = schema.columns.iter().filter(|c| c.pk).collect();
    if pks.len() == 1 && pks[0].data_type.eq_ignore_ascii_case("INTEGER") {
        return Ok(qi(&pks[0].name));
    }
    store
        .query(&format!("SELECT rowid FROM {} LIMIT 0", qi(&schema.name)))
        .map_err(|_| {
            DatabaseCraftError::InvalidInput(format!(
                "table '{}' has no rowid (WITHOUT ROWID); it can be searched but not indexed",
                schema.name
            ))
        })?;
    Ok("rowid".to_string())
}

fn drop_statements(table: &str) -> Vec<String> {
    let idx = index_name(table);
    vec![
        format!("DROP TRIGGER IF EXISTS {}", qi(&format!("{idx}_ai"))),
        format!("DROP TRIGGER IF EXISTS {}", qi(&format!("{idx}_ad"))),
        format!("DROP TRIGGER IF EXISTS {}", qi(&format!("{idx}_au"))),
        format!("DROP TABLE IF EXISTS {}", qi(&idx)),
    ]
}

/// Build (or rebuild) the FTS index of `table` over `columns` (default: its text
/// columns), or remove it with `drop`. SQLite only.
pub fn index(
    store: &DatabaseStore,
    table: &str,
    columns: Option<Vec<String>>,
    drop: bool,
) -> Result<Value, DatabaseCraftError> {
    if store.dialect() != SqlDialect::Sqlite {
        return Err(DatabaseCraftError::InvalidInput(
            "search indexes are for SQLite databases; Postgres tables are searched without one"
                .to_string(),
        ));
    }
    let table = existing_table(store, table)?;
    let run = |stmts: Vec<String>| {
        let pairs: Vec<(String, Vec<Value>)> = stmts.into_iter().map(|s| (s, vec![])).collect();
        store
            .transaction(&pairs)
            .map_err(|(i, e)| DatabaseCraftError::InvalidInput(format!("step {i}: {e}")))
    };
    if drop {
        let existed = is_indexed(store, &table);
        run(drop_statements(&table))?;
        return Ok(json!({ "success": true, "table": table, "dropped": existed }));
    }
    let schema = store.table_schema(&table)?;
    let cols = match columns {
        Some(c) if !c.is_empty() => {
            for name in &c {
                if !schema.columns.iter().any(|col| &col.name == name) {
                    return Err(DatabaseCraftError::InvalidInput(format!(
                        "table '{table}' has no column '{name}'"
                    )));
                }
            }
            c
        }
        _ => text_columns(&schema),
    };
    if cols.is_empty() {
        return Err(DatabaseCraftError::InvalidInput(format!(
            "table '{table}' has no text columns to index; name the columns to index"
        )));
    }
    let key = rowid_column(store, &schema)?;
    let idx = qi(&index_name(&table));
    let t = qi(&table);
    let col_list = cols.iter().map(|c| qi(c)).collect::<Vec<_>>().join(", ");
    let new_vals = cols
        .iter()
        .map(|c| format!("new.{}", qi(c)))
        .collect::<Vec<_>>()
        .join(", ");
    let old_vals = cols
        .iter()
        .map(|c| format!("old.{}", qi(c)))
        .collect::<Vec<_>>()
        .join(", ");
    let key_lit = key
        .trim_matches('"')
        .replace("\"\"", "\"")
        .replace('\'', "''");
    let trig = |suffix: &str| qi(&format!("{}_{suffix}", index_name(&table)));
    let delete_old = format!(
        "INSERT INTO {idx}({idx}, rowid, {col_list}) VALUES ('delete', old.{key}, {old_vals});"
    );
    let insert_new =
        format!("INSERT INTO {idx}(rowid, {col_list}) VALUES (new.{key}, {new_vals});");
    let mut stmts = drop_statements(&table);
    stmts.extend([
        format!(
            "CREATE VIRTUAL TABLE {idx} USING fts5({col_list}, content='{}', content_rowid='{key_lit}', tokenize='unicode61 remove_diacritics 2')",
            table.replace('\'', "''")
        ),
        format!("CREATE TRIGGER {} AFTER INSERT ON {t} BEGIN {insert_new} END", trig("ai")),
        format!("CREATE TRIGGER {} AFTER DELETE ON {t} BEGIN {delete_old} END", trig("ad")),
        format!(
            "CREATE TRIGGER {} AFTER UPDATE ON {t} BEGIN {delete_old} {insert_new} END",
            trig("au")
        ),
        format!("INSERT INTO {idx}({idx}) VALUES ('rebuild')"),
    ]);
    run(stmts)?;
    let rows = store
        .query(&format!("SELECT COUNT(*) FROM {t}"))
        .ok()
        .and_then(|r| {
            r.rows
                .first()
                .and_then(|row| row.first())
                .and_then(Value::as_u64)
        })
        .unwrap_or(0);
    Ok(json!({ "success": true, "table": table, "columns": cols, "rows_indexed": rows }))
}

fn row_object(columns: &[String], row: &[Value]) -> Map<String, Value> {
    columns
        .iter()
        .zip(row)
        .filter(|(c, _)| !c.starts_with("_dbc_"))
        .map(|(c, v)| (c.clone(), v.clone()))
        .collect()
}

/// `…text [match] text…` around the first word found in the row's text columns.
fn scan_snippet(row: &Map<String, Value>, cols: &[String], words: &[String]) -> String {
    let first = words
        .first()
        .map(|w| w.trim_end_matches('*').to_lowercase())
        .unwrap_or_default();
    for c in cols {
        let Some(text) = row.get(c).and_then(Value::as_str) else {
            continue;
        };
        let lower = text.to_lowercase();
        // Lower-casing can change byte lengths; only cut where both strings agree.
        let Some(at) = lower.find(&first).filter(|_| lower.len() == text.len()) else {
            if lower.contains(&first) {
                return text.chars().take(80).collect();
            }
            continue;
        };
        let end = at + first.len();
        let start = text[..at]
            .char_indices()
            .rev()
            .nth(40)
            .map(|(i, _)| i)
            .unwrap_or(0);
        let stop = text[end..]
            .char_indices()
            .nth(40)
            .map(|(i, _)| end + i)
            .unwrap_or(text.len());
        return format!(
            "{}{}[{}]{}{}",
            if start > 0 { "…" } else { "" },
            &text[start..at],
            &text[at..end],
            &text[end..stop],
            if stop < text.len() { "…" } else { "" }
        );
    }
    String::new()
}

fn search_indexed(
    store: &DatabaseStore,
    table: &str,
    words: &[String],
    limit: usize,
    offset: usize,
) -> Result<(Vec<Value>, bool), DatabaseCraftError> {
    let schema = store.table_schema(table)?;
    let key = rowid_column(store, &schema)?;
    let idx = qi(&index_name(table));
    let sql = format!(
        "SELECT t.*, snippet({idx}, -1, '[', ']', '…', 12) AS _dbc_snippet, bm25({idx}) AS _dbc_rank \
         FROM {idx} JOIN {} AS t ON t.{key} = {idx}.rowid \
         WHERE {idx} MATCH ?1 ORDER BY _dbc_rank LIMIT ?2 OFFSET ?3",
        qi(table)
    );
    let r = store.query_params(
        &sql,
        &[json!(fts_query(words)), json!(limit + 1), json!(offset)],
    )?;
    let more = r.rows.len() > limit;
    let pos = |name: &str| r.columns.iter().position(|c| c == name);
    let (sp, rp) = (pos("_dbc_snippet"), pos("_dbc_rank"));
    let hits = r
        .rows
        .iter()
        .take(limit)
        .map(|row| {
            json!({
                "row": row_object(&r.columns, row),
                "snippet": sp.and_then(|i| row.get(i)).cloned().unwrap_or(Value::Null),
                "rank": rp.and_then(|i| row.get(i)).cloned().unwrap_or(Value::Null),
            })
        })
        .collect();
    Ok((hits, more))
}

fn search_scan(
    store: &DatabaseStore,
    table: &str,
    words: &[String],
    limit: usize,
    offset: usize,
) -> Result<Option<(Vec<Value>, bool)>, DatabaseCraftError> {
    let schema = store.table_schema(table)?;
    let cols = text_columns(&schema);
    if cols.is_empty() {
        return Ok(None);
    }
    let pg = store.dialect() == SqlDialect::Postgres;
    let mut params = Vec::new();
    let mut clauses = Vec::new();
    for w in words {
        let stem = w.trim_end_matches('*');
        let pattern = format!(
            "%{}%",
            stem.replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        );
        params.push(json!(pattern));
        let n = params.len();
        let any: Vec<String> = cols
            .iter()
            .map(|c| {
                if pg {
                    format!("CAST({} AS TEXT) ILIKE ?{n} ESCAPE '\\'", qi(c))
                } else {
                    format!("CAST({} AS TEXT) LIKE ?{n} ESCAPE '\\'", qi(c))
                }
            })
            .collect();
        clauses.push(format!("({})", any.join(" OR ")));
    }
    params.push(json!(limit + 1));
    params.push(json!(offset));
    let (l, o) = (params.len() - 1, params.len());
    let sql = format!(
        "SELECT * FROM {} WHERE {} LIMIT ?{l} OFFSET ?{o}",
        qi(table),
        clauses.join(" AND ")
    );
    let r = store.query_params(&sql, &params)?;
    let more = r.rows.len() > limit;
    let hits = r
        .rows
        .iter()
        .take(limit)
        .map(|row| {
            let obj = row_object(&r.columns, row);
            let snippet = scan_snippet(&obj, &cols, words);
            json!({ "row": obj, "snippet": snippet })
        })
        .collect();
    Ok(Some((hits, more)))
}

/// Search one table, or every table when `table` is None.
pub fn search(
    store: &DatabaseStore,
    query: &str,
    table: Option<&str>,
    limit: usize,
    offset: usize,
) -> Result<Value, DatabaseCraftError> {
    let words = words(query);
    if words.is_empty() {
        return Err(DatabaseCraftError::InvalidInput(
            "the search text has no words".to_string(),
        ));
    }
    let limit = limit.clamp(1, MAX_LIMIT);
    let tables = match table {
        Some(t) => vec![existing_table(store, t)?],
        None => store.list_tables()?,
    };
    let mut results = Vec::new();
    let mut total = 0;
    for t in &tables {
        let (method, found) = if is_indexed(store, t) {
            (
                "index",
                Some(search_indexed(store, t, &words, limit, offset)?),
            )
        } else {
            ("scan", search_scan(store, t, &words, limit, offset)?)
        };
        let Some((hits, more)) = found else { continue };
        if hits.is_empty() {
            continue;
        }
        total += hits.len();
        results.push(json!({ "table": t, "method": method, "hits": hits, "has_more": more }));
    }
    Ok(json!({
        "success": true,
        "query": query,
        "tables_searched": tables.len(),
        "total_hits": total,
        "results": results,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_and_fts_query() {
        assert_eq!(words("Müller, Jörg"), ["Müller", "Jörg"]);
        assert_eq!(words("wien* \"x\" -- ;"), ["wien*", "x"]);
        assert_eq!(fts_query(&words("Müller jö*")), "\"Müller\" \"jö\"*");
        assert!(words(" ,;- ").is_empty());
    }
}
