//! Text typed into a cell becomes a value of the column's own type, never a guess.

use databasecraft_store::{DatabaseStore, SqlDialect};
use serde_json::Value;

/// The value to store for `text` typed into `table.col`. Text columns keep every character
/// ("007", "+43...", "1e5", "null"). In other columns `null` means no value.
pub fn typed_value(store: &DatabaseStore, table: &str, col: &str, text: &str) -> Value {
    let declared = store
        .table_schema(table)
        .ok()
        .and_then(|s| {
            s.columns
                .into_iter()
                .find(|c| c.name.eq_ignore_ascii_case(col))
        })
        .map(|c| c.data_type.to_uppercase())
        .unwrap_or_default();
    let as_text = || Value::String(text.to_string());

    // SQLite's own rules for reading a declared type, in its order.
    let integer = declared.contains("INT");
    if !integer
        && ["CHAR", "CLOB", "TEXT"]
            .iter()
            .any(|t| declared.contains(t))
    {
        return as_text();
    }
    if text.eq_ignore_ascii_case("null") {
        return Value::Null;
    }
    if store.dialect() != SqlDialect::Sqlite {
        return as_text(); // the server casts it to the column's type
    }
    if !integer && (declared.is_empty() || declared.contains("BLOB")) {
        // No declared type: a number only when it reads back exactly as typed.
        return match serde_json::from_str::<Value>(text) {
            Ok(Value::Number(n)) if n.to_string() == text => Value::Number(n),
            _ => as_text(),
        };
    }
    match text.parse::<bool>() {
        Ok(b) => Value::Bool(b),
        Err(_) => as_text(), // SQLite turns it into a number when the column asks for one
    }
}
