//! Query results as CSV (RFC 4180): comma separated, CRLF line ends, fields
//! quoted when they hold a comma, quote, line break or edge space. Files start
//! with a UTF-8 byte order mark so Excel reads non-ASCII text correctly.
//!
//! Values are written as they are: NULL as an empty field, numbers and
//! booleans as text, JSON arrays and objects as compact JSON.

use serde_json::Value;
use std::path::Path;

const BOM: &str = "\u{FEFF}";

fn field(text: &str) -> String {
    let needs_quotes =
        text.contains([',', '"', '\n', '\r']) || text.starts_with(' ') || text.ends_with(' ');
    if needs_quotes {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

fn cell(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(s) => field(s),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        other => field(&other.to_string()),
    }
}

/// CSV text for `columns` (header names) and `rows` (arrays of values), no BOM.
pub fn to_csv(columns: &[Value], rows: &[Value]) -> String {
    let mut out = String::new();
    let header: Vec<String> = columns
        .iter()
        .map(|c| field(c.as_str().unwrap_or_default()))
        .collect();
    out.push_str(&header.join(","));
    out.push_str("\r\n");
    for row in rows {
        let cells: Vec<String> = row
            .as_array()
            .map(|r| r.iter().map(cell).collect())
            .unwrap_or_default();
        out.push_str(&cells.join(","));
        out.push_str("\r\n");
    }
    out
}

/// Write a query result (`{"columns": [...], "rows": [[...]]}`) to `path` with
/// a UTF-8 BOM. Returns the number of data rows written.
pub fn write_result(path: &Path, result: &Value) -> std::io::Result<usize> {
    let columns = result["columns"].as_array().cloned().unwrap_or_default();
    let rows = result["rows"].as_array().cloned().unwrap_or_default();
    std::fs::write(path, format!("{BOM}{}", to_csv(&columns, &rows)))?;
    Ok(rows.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn quotes_only_what_needs_quoting() {
        let cols = [json!("id"), json!("name"), json!("note")];
        let rows = [
            json!([1, "Anna", null]),
            json!([2, "Müller, Jörg", "said \"hi\""]),
            json!([3.5, " padded ", "two\nlines"]),
            json!([true, ["a", 1], {"k": "v"}]),
        ];
        assert_eq!(
            to_csv(&cols, &rows),
            "id,name,note\r\n\
             1,Anna,\r\n\
             2,\"Müller, Jörg\",\"said \"\"hi\"\"\"\r\n\
             3.5,\" padded \",\"two\nlines\"\r\n\
             true,\"[\"\"a\"\",1]\",\"{\"\"k\"\":\"\"v\"\"}\"\r\n"
        );
    }

    #[test]
    fn empty_result_is_just_the_header() {
        assert_eq!(to_csv(&[json!("a"), json!("b")], &[]), "a,b\r\n");
    }

    #[test]
    fn file_starts_with_bom_and_counts_rows() -> Result<(), Box<dyn std::error::Error>> {
        let path = std::env::temp_dir().join(format!("dbcraft-csv-{}.csv", std::process::id()));
        let n = write_result(&path, &json!({"columns": ["x"], "rows": [[1], [2]]}))?;
        assert_eq!(n, 2);
        let text = std::fs::read_to_string(&path)?;
        assert_eq!(text, "\u{FEFF}x\r\n1\r\n2\r\n");
        std::fs::remove_file(&path)?;
        Ok(())
    }
}
