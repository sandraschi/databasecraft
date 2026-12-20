//! Compare the schemas of two databases: tables only on one side, and for
//! tables on both sides the columns, foreign keys and indexes that differ.
//!
//! Names match case-insensitively (SQLite treats them that way). Column order
//! is ignored; a column differs when its type, NOT NULL, default or primary-key
//! flag differs. Indexes are compared by name and only where both sides can
//! list them (SQLite).

use databasecraft_store::{ColumnInfo, DatabaseStore, ForeignKeyInfo, StoreError, TableSchema};
use serde::Serialize;
use std::collections::BTreeMap;

/// One side of a comparison: every table with its indexes (None: not listable).
pub struct Snapshot {
    pub tables: Vec<(TableSchema, Option<Vec<String>>)>,
}

impl Snapshot {
    pub fn of(store: &DatabaseStore) -> Result<Self, StoreError> {
        let full = store.inspect_all()?;
        let tables = full
            .tables
            .into_iter()
            .map(|t| {
                let idx = store.list_indexes(&t.name).ok();
                (t, idx)
            })
            .collect();
        Ok(Snapshot { tables })
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ColumnChange {
    pub column: String,
    pub left: String,
    pub right: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct TableDiff {
    pub table: String,
    pub columns_only_left: Vec<String>,
    pub columns_only_right: Vec<String>,
    pub columns_changed: Vec<ColumnChange>,
    pub foreign_keys_only_left: Vec<String>,
    pub foreign_keys_only_right: Vec<String>,
    pub indexes_only_left: Vec<String>,
    pub indexes_only_right: Vec<String>,
}

impl TableDiff {
    fn is_empty(&self) -> bool {
        self.columns_only_left.is_empty()
            && self.columns_only_right.is_empty()
            && self.columns_changed.is_empty()
            && self.foreign_keys_only_left.is_empty()
            && self.foreign_keys_only_right.is_empty()
            && self.indexes_only_left.is_empty()
            && self.indexes_only_right.is_empty()
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct SchemaDiff {
    /// Tables (with their column definitions) only in the left database.
    pub tables_only_left: Vec<String>,
    pub tables_only_right: Vec<String>,
    pub tables_changed: Vec<TableDiff>,
    /// Tables on both sides with no difference.
    pub tables_same: usize,
}

impl SchemaDiff {
    pub fn is_identical(&self) -> bool {
        self.tables_only_left.is_empty()
            && self.tables_only_right.is_empty()
            && self.tables_changed.is_empty()
    }
}

/// `INTEGER NOT NULL DEFAULT 0 PRIMARY KEY` style text for one column.
pub fn describe_column(c: &ColumnInfo) -> String {
    let mut s = if c.data_type.trim().is_empty() {
        "(no type)".to_string()
    } else {
        c.data_type.trim().to_uppercase()
    };
    if c.notnull {
        s.push_str(" NOT NULL");
    }
    if let Some(d) = &c.dflt_value {
        s.push_str(&format!(" DEFAULT {d}"));
    }
    if c.pk {
        s.push_str(" PRIMARY KEY");
    }
    s
}

fn describe_fk(f: &ForeignKeyInfo) -> String {
    format!("{} -> {}({})", f.from, f.table, f.to)
}

fn key(name: &str) -> String {
    name.to_lowercase()
}

/// Names in `a` but not in `b` (case ignored), in `a`'s order.
fn only_in(a: &[String], b: &[String]) -> Vec<String> {
    a.iter()
        .filter(|x| !b.iter().any(|y| y.eq_ignore_ascii_case(x)))
        .cloned()
        .collect()
}

fn diff_table(
    name: &str,
    l: &TableSchema,
    r: &TableSchema,
    li: &Option<Vec<String>>,
    ri: &Option<Vec<String>>,
) -> TableDiff {
    let mut d = TableDiff {
        table: name.to_string(),
        ..Default::default()
    };
    let lcols: BTreeMap<String, &ColumnInfo> =
        l.columns.iter().map(|c| (key(&c.name), c)).collect();
    let rcols: BTreeMap<String, &ColumnInfo> =
        r.columns.iter().map(|c| (key(&c.name), c)).collect();
    for c in &l.columns {
        match rcols.get(&key(&c.name)) {
            None => d.columns_only_left.push(c.name.clone()),
            Some(rc) => {
                let (ld, rd) = (describe_column(c), describe_column(rc));
                if ld != rd {
                    d.columns_changed.push(ColumnChange {
                        column: c.name.clone(),
                        left: ld,
                        right: rd,
                    });
                }
            }
        }
    }
    for c in &r.columns {
        if !lcols.contains_key(&key(&c.name)) {
            d.columns_only_right.push(c.name.clone());
        }
    }
    let lf: Vec<String> = l.foreign_keys.iter().map(describe_fk).collect();
    let rf: Vec<String> = r.foreign_keys.iter().map(describe_fk).collect();
    d.foreign_keys_only_left = only_in(&lf, &rf);
    d.foreign_keys_only_right = only_in(&rf, &lf);
    if let (Some(li), Some(ri)) = (li, ri) {
        d.indexes_only_left = only_in(li, ri);
        d.indexes_only_right = only_in(ri, li);
    }
    d
}

/// Compare two snapshots ("left" is usually the open database).
pub fn diff(left: &Snapshot, right: &Snapshot) -> SchemaDiff {
    let mut out = SchemaDiff::default();
    let rmap: BTreeMap<String, &(TableSchema, Option<Vec<String>>)> =
        right.tables.iter().map(|t| (key(&t.0.name), t)).collect();
    let lnames: Vec<String> = left.tables.iter().map(|t| key(&t.0.name)).collect();
    for (lt, li) in &left.tables {
        match rmap.get(&key(&lt.name)) {
            None => out.tables_only_left.push(lt.name.clone()),
            Some((rt, ri)) => {
                let d = diff_table(&lt.name, lt, rt, li, ri);
                if d.is_empty() {
                    out.tables_same += 1;
                } else {
                    out.tables_changed.push(d);
                }
            }
        }
    }
    for (rt, _) in &right.tables {
        if !lnames.contains(&key(&rt.name)) {
            out.tables_only_right.push(rt.name.clone());
        }
    }
    out
}

/// Open the other side read-only: a `postgres://` URL or `key=value` string
/// connects to a server, anything else must be an existing database file.
pub fn open_other(spec: &str) -> Result<DatabaseStore, StoreError> {
    let s = spec.trim();
    if s.starts_with("postgres://") || s.starts_with("postgresql://") || s.contains("host=") {
        DatabaseStore::connect_postgres(s)
    } else if std::path::Path::new(s).is_file() {
        DatabaseStore::open_existing(s)
    } else {
        Err(StoreError::InvalidInput(format!(
            "'{s}' is not an existing database file or a postgres:// URL"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(sql: &str) -> Result<DatabaseStore, Box<dyn std::error::Error>> {
        let s = DatabaseStore::open_in_memory()?;
        s.execute(sql)?;
        Ok(s)
    }

    #[test]
    fn finds_tables_columns_keys_and_indexes() -> Result<(), Box<dyn std::error::Error>> {
        let left = store(
            "CREATE TABLE customers (id INTEGER PRIMARY KEY, name TEXT NOT NULL, phone TEXT);
             CREATE TABLE orders (id INTEGER PRIMARY KEY, customer_id INTEGER REFERENCES customers(id), total REAL);
             CREATE INDEX idx_orders_customer ON orders(customer_id);
             CREATE TABLE legacy (id INTEGER);
             CREATE TABLE same (id INTEGER PRIMARY KEY, v TEXT);",
        )?;
        let right = store(
            "CREATE TABLE Customers (id INTEGER PRIMARY KEY, name TEXT, email TEXT);
             CREATE TABLE orders (id INTEGER PRIMARY KEY, customer_id INTEGER, total NUMERIC DEFAULT 0);
             CREATE TABLE invoices (id INTEGER PRIMARY KEY);
             CREATE TABLE same (v TEXT, id INTEGER PRIMARY KEY);",
        )?;
        let d = diff(&Snapshot::of(&left)?, &Snapshot::of(&right)?);
        assert_eq!(d.tables_only_left, ["legacy"]);
        assert_eq!(d.tables_only_right, ["invoices"]);
        assert_eq!(d.tables_same, 1, "column order alone must not count");

        let cust = d
            .tables_changed
            .iter()
            .find(|t| t.table == "customers")
            .ok_or("customers")?;
        assert_eq!(cust.columns_only_left, ["phone"]);
        assert_eq!(cust.columns_only_right, ["email"]);
        assert_eq!(
            cust.columns_changed,
            [ColumnChange {
                column: "name".into(),
                left: "TEXT NOT NULL".into(),
                right: "TEXT".into()
            }]
        );

        let ord = d
            .tables_changed
            .iter()
            .find(|t| t.table == "orders")
            .ok_or("orders")?;
        assert_eq!(ord.foreign_keys_only_left, ["customer_id -> customers(id)"]);
        assert!(ord.foreign_keys_only_right.is_empty());
        assert_eq!(ord.indexes_only_left, ["idx_orders_customer"]);
        assert_eq!(ord.columns_changed[0].right, "NUMERIC DEFAULT 0");
        assert!(!d.is_identical());
        Ok(())
    }

    #[test]
    fn same_schema_is_identical() -> Result<(), Box<dyn std::error::Error>> {
        let sql = "CREATE TABLE a (id INTEGER PRIMARY KEY, x TEXT); CREATE INDEX ix ON a(x);";
        let d = diff(&Snapshot::of(&store(sql)?)?, &Snapshot::of(&store(sql)?)?);
        assert!(d.is_identical());
        assert_eq!(d.tables_same, 1);
        Ok(())
    }

    #[test]
    fn other_must_exist() {
        assert!(open_other("Z:/no/such/file.dbcraft").is_err());
    }
}
