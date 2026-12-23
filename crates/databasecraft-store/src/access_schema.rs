//! Access table definitions as SQLite tables: the schema half of [`crate::access_import`].
//!
//! Text columns get `COLLATE NOCASE`, because Access compares text without regard to
//! case: keys and relationships that hold there would otherwise break here.
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]

use crate::access_import::{access_err, ImportReport, IssueLevel};
use crate::StoreError;
use jetdb::{
    column_flags, index_flags, index_type, CatalogEntry, ColumnDef, ColumnType, ComplexKind,
    IndexDef, ObjectType, PageReader, PropMapType, TableDef, TableRows, Value,
};
use std::collections::{HashMap, HashSet};

/// How the values of a column are stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Plain,
    /// Currency / Decimal kept as text: some value has more digits than a float holds.
    ExactDecimal,
    /// A JSON array of the values.
    MultiValue,
    /// A number; the files are in a child table under that number.
    Attachment,
}

pub(crate) struct ColumnPlan {
    pub name: String,
    /// Index in `TableDef::columns`.
    pub source: usize,
    pub kind: Kind,
    pub child_table: Option<String>,
    /// Type and constraints after the column name.
    decl: String,
}

pub(crate) struct TablePlan {
    pub name: String,
    pub def: TableDef,
    pub columns: Vec<ColumnPlan>,
    pub index_sql: Vec<String>,
    /// `PRIMARY KEY (...)` and `FOREIGN KEY (...) ...` clauses.
    pub constraints: Vec<String>,
}

pub(crate) fn qi(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

pub(crate) fn list(names: &[&str]) -> String {
    names.iter().map(|n| qi(n)).collect::<Vec<_>>().join(", ")
}

impl TablePlan {
    pub fn create_sql(&self) -> String {
        let mut parts: Vec<String> = self
            .columns
            .iter()
            .map(|c| format!("{} {}", qi(&c.name), c.decl))
            .collect();
        parts.extend(self.constraints.iter().cloned());
        let mut sql = format!(
            "CREATE TABLE {} (\n  {}\n);",
            qi(&self.name),
            parts.join(",\n  ")
        );
        for c in &self.columns {
            if let Some(child) = &c.child_table {
                sql.push_str(&format!(
                    "\nCREATE TABLE {} (attachment_id INTEGER NOT NULL REFERENCES {} ({}) \
                     ON DELETE CASCADE, file_name TEXT, file_type TEXT, data BLOB);",
                    qi(child),
                    qi(&self.name),
                    qi(&c.name)
                ));
            }
        }
        sql
    }

    pub fn insert_sql(&self) -> String {
        let names: Vec<&str> = self.columns.iter().map(|c| c.name.as_str()).collect();
        let marks: Vec<String> = (1..=names.len()).map(|n| format!("?{n}")).collect();
        format!(
            "INSERT INTO {} ({}) VALUES ({});",
            qi(&self.name),
            list(&names),
            marks.join(", ")
        )
    }
}

/// Names already used, compared as SQLite does (ASCII case ignored).
#[derive(Default)]
pub(crate) struct Names(HashSet<String>);

impl Names {
    pub fn claim(&mut self, wanted: &str) -> String {
        let mut name = wanted.to_string();
        let mut n = 2;
        while !self.0.insert(name.to_ascii_lowercase()) {
            name = format!("{wanted}_{n}");
            n += 1;
        }
        name
    }
}

pub(crate) fn plan(
    reader: &mut PageReader,
    catalog: &[CatalogEntry],
    report: &mut ImportReport,
) -> Result<Vec<TablePlan>, StoreError> {
    let defs = jetdb::ddl::schema_tables(reader, catalog, None).map_err(access_err)?;
    let mut names = Names::default();
    let mut plans = Vec::with_capacity(defs.len());
    // Access table name -> SQLite table name. Real tables first, so that a child
    // table for attachments can never take the name of one.
    let mut renamed = HashMap::new();
    for def in &defs {
        let lower = def.name.to_ascii_lowercase();
        let wanted = if lower.starts_with("sqlite_") || lower.starts_with("_dbcraft_") {
            format!(
                "access{}{}",
                if lower.starts_with('_') { "" } else { "_" },
                def.name
            )
        } else {
            def.name.clone()
        };
        let name = names.claim(&wanted);
        if name != def.name {
            report.issue(
                IssueLevel::Changed,
                &def.name,
                format!("imported as '{name}': SQLite reserves the original name"),
            );
        }
        renamed.insert(def.name.clone(), name);
    }
    for def in defs {
        let name = renamed[&def.name].clone();
        plans.push(plan_table(reader, catalog, name, def, &mut names, report)?);
    }
    crate::access_links::add_relationships(reader, catalog, &mut plans, &mut names, report)?;
    Ok(plans)
}

fn plan_table(
    reader: &mut PageReader,
    catalog: &[CatalogEntry],
    name: String,
    def: TableDef,
    names: &mut Names,
    report: &mut ImportReport,
) -> Result<TablePlan, StoreError> {
    let props = properties(reader, catalog, &def.name);
    let prop = |column: &str, key: &str| -> Option<String> {
        match props.get(&(column.to_string(), key.to_string())) {
            Some(Value::Text(s)) if !s.trim().is_empty() => Some(s.trim().to_string()),
            _ => None,
        }
    };
    if let Some(rule) = prop("", "ValidationRule") {
        report.issue(
            IssueLevel::Skipped,
            &name,
            format!("validation rule: {rule}"),
        );
    }
    let facts = scan(reader, catalog, &def)?;
    let pk_index = def
        .indexes
        .iter()
        .find(|i| i.index_type == index_type::PRIMARY);
    let pk = pk_index.map(|i| index_columns(&def, i)).unwrap_or_default();

    let mut order: Vec<usize> = (0..def.columns.len()).collect();
    order.sort_by_key(|&i| def.columns[i].display_index);
    let mut columns = Vec::new();
    let mut rowid_pk = false;
    for source in order {
        let col = &def.columns[source];
        let object = format!("{name}.{}", col.name);
        if col.is_hidden() {
            continue;
        }
        let (mut decl, kind) = match col.col_type {
            ColumnType::ComplexType => match complex_kind(reader, catalog, &def, col)? {
                ComplexKind::MultiValue => {
                    report.issue(
                        IssueLevel::Changed,
                        &object,
                        "multi-value field: the values are stored as a JSON array",
                    );
                    ("TEXT".to_string(), Kind::MultiValue)
                }
                ComplexKind::Attachment => ("INTEGER UNIQUE".to_string(), Kind::Attachment),
                other => {
                    report.issue(
                        IssueLevel::Skipped,
                        &object,
                        format!("column type not supported ({other:?})"),
                    );
                    continue;
                }
            },
            ColumnType::Unknown(code) => {
                report.issue(
                    IssueLevel::Skipped,
                    &object,
                    format!("unknown column type {code}"),
                );
                continue;
            }
            ColumnType::Money | ColumnType::Numeric if facts.inexact.contains(&source) => {
                report.issue(
                    IssueLevel::Changed,
                    &object,
                    "stored as text: some values have more digits than a SQLite number can hold",
                );
                ("TEXT".to_string(), Kind::ExactDecimal)
            }
            _ => (sql_type(col), Kind::Plain),
        };
        let child_table = (kind == Kind::Attachment).then(|| {
            let child = names.claim(&format!("{name}_{}", col.name));
            report.issue(
                IssueLevel::Changed,
                &object,
                format!("attachments: the files are in the table '{child}'"),
            );
            child
        });
        let integer = matches!(
            col.col_type,
            ColumnType::Byte | ColumnType::Int | ColumnType::Long | ColumnType::BigInt
        );
        if pk == [col.name.as_str()] && integer {
            decl = "INTEGER PRIMARY KEY".to_string();
            rowid_pk = true;
        } else if col.flags & column_flags::NULLABLE == 0 && kind != Kind::Attachment {
            if facts.nulls.contains(&source) {
                report.issue(
                    IssueLevel::Changed,
                    &object,
                    "marked as required in Access, but some rows have no value: NOT NULL left out",
                );
            } else {
                decl.push_str(" NOT NULL");
            }
        }
        if let Some(expr) = prop(&col.name, "DefaultValue") {
            match default_sql(&expr) {
                Some(sql) => decl.push_str(&format!(" DEFAULT {sql}")),
                // AutoNumber fields carry GenUniqueID() and the like: nothing is lost.
                None if col.is_auto_number() => {}
                None => report.issue(
                    IssueLevel::Skipped,
                    &object,
                    format!("default value: {expr}"),
                ),
            }
        }
        if let Some(rule) = prop(&col.name, "ValidationRule") {
            report.issue(
                IssueLevel::Skipped,
                &object,
                format!("validation rule: {rule}"),
            );
        }
        if col.is_calculated {
            let formula = prop(&col.name, "Expression").unwrap_or_default();
            report.issue(
                IssueLevel::Changed,
                &object,
                format!("calculated column: values copied, the formula is not: {formula}"),
            );
        }
        if col.col_type == ColumnType::Ole {
            report.issue(
                IssueLevel::Changed,
                &object,
                "OLE object: copied byte for byte, including the wrapper Access may add",
            );
        }
        columns.push(ColumnPlan {
            name: col.name.clone(),
            source,
            kind,
            child_table,
            decl,
        });
    }

    let mut constraints = Vec::new();
    if !pk.is_empty() && !rowid_pk {
        constraints.push(format!("PRIMARY KEY ({})", list(&pk)));
    }
    let index_sql = index_sql(&name, &def, &columns, &pk, names);
    Ok(TablePlan {
        name,
        columns,
        index_sql,
        constraints,
        def,
    })
}

fn sql_type(col: &ColumnDef) -> String {
    match col.col_type {
        ColumnType::Boolean => "BOOLEAN".into(),
        ColumnType::Byte | ColumnType::Int | ColumnType::Long | ColumnType::BigInt => {
            "INTEGER".into()
        }
        ColumnType::Float | ColumnType::Double => "REAL".into(),
        ColumnType::Money => "DECIMAL(19,4)".into(),
        ColumnType::Numeric if col.precision > 0 => {
            format!("DECIMAL({},{})", col.precision, col.scale)
        }
        ColumnType::Numeric => "DECIMAL".into(),
        ColumnType::Timestamp | ColumnType::DateTimeExtended => "DATETIME".into(),
        ColumnType::Binary | ColumnType::Ole => "BLOB".into(),
        _ => "TEXT COLLATE NOCASE".into(),
    }
}

/// Property values by (column name, property name); the table itself is `""`.
fn properties(
    reader: &PageReader,
    catalog: &[CatalogEntry],
    table: &str,
) -> HashMap<(String, String), Value> {
    let Some(entry) = catalog
        .iter()
        .find(|e| e.object_type == ObjectType::Table && e.name == table)
    else {
        return HashMap::new();
    };
    let Ok(props) = jetdb::entry_properties(entry, reader.text_encoding()) else {
        return HashMap::new();
    };
    props
        .maps
        .into_iter()
        .flat_map(|m| {
            let owner = if m.map_type == PropMapType::Column {
                m.name
            } else {
                String::new()
            };
            m.properties
                .into_iter()
                .map(move |p| ((owner.clone(), p.name), p.value))
        })
        .collect()
}

/// What the data says about its columns, by index in `TableDef::columns`.
#[derive(Default)]
struct Facts {
    /// Required columns with an empty value.
    nulls: HashSet<usize>,
    /// Currency / Decimal columns with a value a float cannot hold exactly.
    inexact: HashSet<usize>,
}

fn scan(
    reader: &mut PageReader,
    catalog: &[CatalogEntry],
    def: &TableDef,
) -> Result<Facts, StoreError> {
    let mut facts = Facts::default();
    let watch: Vec<usize> = (0..def.columns.len())
        .filter(|&i| {
            let c = &def.columns[i];
            c.flags & column_flags::NULLABLE == 0
                || matches!(c.col_type, ColumnType::Money | ColumnType::Numeric)
        })
        .collect();
    if watch.is_empty() {
        return Ok(facts);
    }
    let calculated = jetdb::calculated_column_types_in(catalog, def);
    let mut rows = TableRows::new(def, &calculated).with_columns(&watch);
    while let Some(row) = rows.next_row(reader).map_err(access_err)? {
        for &i in &watch {
            match &row.values[i] {
                Value::Null if def.columns[i].flags & column_flags::NULLABLE == 0 => {
                    facts.nulls.insert(i);
                }
                Value::Money(s) | Value::Numeric(s) if !fits_float(s) => {
                    facts.inexact.insert(i);
                }
                _ => {}
            }
        }
    }
    Ok(facts)
}

/// Whether the fixed-point text comes back unchanged from an `f64`.
fn fits_float(text: &str) -> bool {
    let decimals = text.split_once('.').map_or(0, |(_, d)| d.len());
    text.parse::<f64>()
        .is_ok_and(|n| format!("{n:.decimals$}") == text)
}

/// An Access default value as a SQLite `DEFAULT`, for the forms that mean the same.
fn default_sql(expr: &str) -> Option<String> {
    let e = expr.trim().trim_start_matches('=').trim();
    if e.parse::<f64>().is_ok_and(f64::is_finite) {
        return Some(e.to_string());
    }
    for quote in ['"', '\''] {
        let inner = e.strip_prefix(quote).and_then(|r| r.strip_suffix(quote));
        if let Some(inner) = inner {
            let doubled = format!("{quote}{quote}");
            // A lone quote inside means this is an expression, not one literal.
            if inner.replace(&doubled, "").contains(quote) {
                return None;
            }
            let text = inner.replace(&doubled, &quote.to_string());
            return Some(format!("'{}'", text.replace('\'', "''")));
        }
    }
    match e.to_ascii_lowercase().as_str() {
        "yes" | "true" | "on" => Some("1".into()),
        "no" | "false" | "off" => Some("0".into()),
        "now()" => Some("(datetime('now', 'localtime'))".into()),
        "date()" => Some("(datetime('now', 'localtime', 'start of day'))".into()),
        _ => None,
    }
}

fn complex_kind(
    reader: &mut PageReader,
    catalog: &[CatalogEntry],
    def: &TableDef,
    col: &ColumnDef,
) -> Result<ComplexKind, StoreError> {
    Ok(jetdb::read_complex_column(reader, catalog, def, col)
        .map_err(access_err)?
        .map_or(ComplexKind::Unknown, |c| c.kind()))
}

pub(crate) fn index_columns<'a>(def: &'a TableDef, index: &IndexDef) -> Vec<&'a str> {
    index
        .columns
        .iter()
        .filter_map(|ic| {
            def.columns
                .iter()
                .find(|c| c.col_num == ic.col_num)
                .map(|c| c.name.as_str())
        })
        .collect()
}

/// `CREATE INDEX` statements, without the primary key and without duplicates
/// (Access keeps its own index for every relationship).
fn index_sql(
    table: &str,
    def: &TableDef,
    columns: &[ColumnPlan],
    pk: &[&str],
    names: &mut Names,
) -> Vec<String> {
    let unique = |i: &IndexDef| i.flags & index_flags::UNIQUE != 0;
    let mut wanted: Vec<&IndexDef> = def
        .indexes
        .iter()
        .filter(|i| i.index_type != index_type::PRIMARY && !i.columns.is_empty())
        .collect();
    // Unique first: a plain index on the same columns adds nothing to it.
    wanted.sort_by_key(|i| !unique(i));
    let mut seen: HashSet<Vec<&str>> = HashSet::from([pk.to_vec()]);
    let mut out = Vec::new();
    for index in wanted {
        let cols = index_columns(def, index);
        let imported = cols.iter().all(|c| {
            columns
                .iter()
                .any(|p| p.name == *c && matches!(p.kind, Kind::Plain | Kind::ExactDecimal))
        });
        if !imported || cols.len() != index.columns.len() || !seen.insert(cols.clone()) {
            continue;
        }
        let name = names.claim(&format!("idx_{table}_{}", cols.join("_")));
        out.push(format!(
            "CREATE {}INDEX {} ON {} ({});",
            if unique(index) { "UNIQUE " } else { "" },
            qi(&name),
            qi(table),
            list(&cols)
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_translate_only_when_they_mean_the_same() {
        let cases = [
            ("5", Some("5")),
            ("=0", Some("0")),
            ("\"it's \"\"so\"\"\"", Some("'it''s \"so\"'")),
            ("Yes", Some("1")),
            ("Now()", Some("(datetime('now', 'localtime'))")),
            ("\"a\" & \"b\"", None),
            ("Nz([x],0)", None),
        ];
        for (expr, want) in cases {
            assert_eq!(default_sql(expr).as_deref(), want, "{expr}");
        }
    }

    #[test]
    fn floats_are_used_only_where_no_digit_is_lost() {
        assert!(fits_float("123456789.1234"));
        assert!(fits_float("-0.0001"));
        assert!(!fits_float("922337203685477.5807"));
    }

    #[test]
    fn names_are_unique_ignoring_case() {
        let mut names = Names::default();
        assert_eq!(names.claim("Orders"), "Orders");
        assert_eq!(names.claim("orders"), "orders_2");
    }
}
