//! Guards on the write path: a cell edit changes exactly one row, a transaction cannot end
//! itself, and a failed import leaves nothing open.

use crate::{DatabaseStore, SqlDialect, StoreError};
use rusqlite::Connection;
use serde_json::Value;

impl DatabaseStore {
    /// Write one cell and return the value it had. Fails, changing nothing, unless exactly
    /// one row has `pk_col = pk_val`, or when the cell holds binary data.
    pub fn replace_cell(
        &self,
        table: &str,
        pk_col: &str,
        pk_val: &Value,
        col: &str,
        new_val: &Value,
    ) -> Result<Value, StoreError> {
        for name in [table, pk_col, col] {
            Self::validate_ident(name)?;
        }
        // Qualified names: SQLite reads an unknown "name" on its own as a text value.
        let sqlite = self.dialect() == SqlDialect::Sqlite;
        if sqlite {
            // A trigger behind a view writes without reporting how many rows it changed.
            let view = self.query_params(
                "SELECT 1 FROM (SELECT type, name FROM sqlite_master
                 UNION ALL SELECT type, name FROM sqlite_temp_master)
                 WHERE type = 'view' AND name = ?1 COLLATE NOCASE",
                &[Value::from(table)],
            )?;
            if !view.rows.is_empty() {
                return Err(StoreError::InvalidInput(format!(
                    "'{table}' is a view, nothing was changed; edit the table it reads from"
                )));
            }
        }
        let kind = if sqlite {
            format!(", typeof(\"{table}\".\"{col}\")")
        } else {
            String::new()
        };
        let found = self.query_params(
            &format!(
                "SELECT \"{table}\".\"{col}\"{kind} FROM \"{table}\"
                 WHERE \"{table}\".\"{pk_col}\" = ?1 LIMIT 2"
            ),
            std::slice::from_ref(pk_val),
        )?;
        let [row] = &found.rows[..] else {
            return Err(if found.rows.is_empty() {
                StoreError::NotFound(format!("no row in '{table}' has {pk_col} = {pk_val}"))
            } else {
                StoreError::InvalidInput(format!(
                    "several rows in '{table}' have {pk_col} = {pk_val}, so nothing was changed; \
                     use an UPDATE statement that names the full key"
                ))
            });
        };
        let binary = if sqlite {
            row.get(1).and_then(Value::as_str) == Some("blob")
        } else {
            let schema = self.table_schema(table)?;
            schema
                .columns
                .iter()
                .any(|c| c.name == col && c.data_type.eq_ignore_ascii_case("bytea"))
        };
        if binary {
            return Err(StoreError::InvalidInput(format!(
                "'{table}.{col}' holds binary data here, which cannot be edited as text"
            )));
        }
        let old = row.first().cloned().unwrap_or(Value::Null);
        // The count is part of the statement, so another program cannot slip a row in between.
        let changed = self.execute_params(
            &format!(
                "UPDATE \"{table}\" SET \"{col}\" = ?1 WHERE \"{pk_col}\" = ?2 AND
                 (SELECT count(*) FROM \"{table}\" AS same WHERE same.\"{pk_col}\" = ?2) = 1"
            ),
            &[new_val.clone(), pk_val.clone()],
        )?;
        if changed != 1 {
            return Err(StoreError::NotFound(format!(
                "nothing was changed: the row with {pk_col} = {pk_val} in '{table}' is gone, or a \
                 trigger refused the edit"
            )));
        }
        Ok(old)
    }
}

/// Whether a statement would begin or end a transaction itself. Databases read comments
/// differently, so a statement counts when any of them would see such a command.
pub(crate) fn controls_transaction(sql: &str) -> bool {
    [(false, false), (false, true), (true, false), (true, true)]
        .iter()
        .any(|(nested, cr_ends)| {
            matches!(
                first_word(sql, *nested, *cr_ends).as_str(),
                "BEGIN"
                    | "START"
                    | "COMMIT"
                    | "END"
                    | "ROLLBACK"
                    | "ABORT"
                    | "SAVEPOINT"
                    | "RELEASE"
                    | "PREPARE"
            )
        })
}

/// The first word after comments. Postgres nests block comments (`nested`) and ends a line
/// comment at a carriage return (`cr_ends`); SQLite does neither.
fn first_word(sql: &str, nested: bool, cr_ends: bool) -> String {
    let mut rest = sql;
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == ';' || c == '\u{feff}');
        rest = if let Some(comment) = rest.strip_prefix("--") {
            comment
                .split_once(|c| c == '\n' || (cr_ends && c == '\r'))
                .map_or("", |(_, after)| after)
        } else if let Some(comment) = rest.strip_prefix("/*") {
            after_block(comment, nested)
        } else {
            break;
        };
    }
    rest.chars()
        .take_while(char::is_ascii_alphabetic)
        .collect::<String>()
        .to_ascii_uppercase()
}

fn after_block(comment: &str, nested: bool) -> &str {
    let mut rest = comment;
    let mut depth = 1;
    while depth > 0 {
        let Some(end) = rest.find("*/") else {
            return "";
        };
        match rest.find("/*").filter(|start| nested && *start < end) {
            Some(start) => {
                depth += 1;
                rest = &rest[start + 2..];
            }
            None => {
                depth -= 1;
                rest = &rest[end + 2..];
            }
        }
    }
    rest
}

/// Run `work` in one transaction: committed when it succeeds, rolled back when it fails.
pub(crate) fn in_transaction<T>(
    conn: &Connection,
    work: impl FnOnce() -> Result<T, StoreError>,
) -> Result<T, StoreError> {
    conn.execute_batch("BEGIN IMMEDIATE")?;
    let done = work().and_then(|out| {
        conn.execute_batch("COMMIT")?;
        Ok(out)
    });
    if done.is_err() {
        let _ = conn.execute_batch("ROLLBACK");
    }
    done
}

/// Whether reading `text` as a number keeps it as written. Codes such as "007", phone
/// numbers such as "+43..." and integers too long for 64 bits are text.
pub(crate) fn is_number(text: &str) -> bool {
    let body = text.strip_prefix('-').unwrap_or(text);
    let mut chars = body.chars();
    let (first, second) = (chars.next(), chars.next());
    let starts_well = first.is_some_and(|c| c.is_ascii_digit() || c == '.');
    let zero_led = first == Some('0') && second.is_some_and(|c| c.is_ascii_digit());
    let whole = body.chars().all(|c| c.is_ascii_digit());
    starts_well
        && !zero_led
        && if whole {
            text.parse::<i64>().is_ok()
        } else {
            text.parse::<f64>().is_ok()
        }
}

/// A number that is surely one: no exponent, and no more digits than a real number can hold.
/// For columns whose type does not say whether they hold numbers or codes.
pub(crate) fn is_plain_number(text: &str) -> bool {
    let digits = text.chars().filter(char::is_ascii_digit).count();
    let plain = |c: char| c.is_ascii_digit() || "-.".contains(c);
    is_number(text) && text.chars().all(plain) && (digits <= 15 || !text.contains('.'))
}

#[cfg(test)]
mod tests {
    use super::controls_transaction;

    #[test]
    fn a_comment_does_not_hide_the_end_of_a_transaction() {
        // Postgres nests block comments and ends a line comment at a carriage return.
        for sql in [
            "/* /* */ */ COMMIT",
            "--x\rCOMMIT",
            "--x\rSELECT\nCOMMIT",
            "PREPARE TRANSACTION 'x'",
        ] {
            assert!(controls_transaction(sql), "{sql:?}");
        }
        for sql in [
            "/* COMMIT */ SELECT 1",
            "-- COMMIT\nSELECT 1",
            "UPDATE t SET a = 'COMMIT'",
        ] {
            assert!(!controls_transaction(sql), "{sql:?}");
        }
    }
}
