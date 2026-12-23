//! Access import against files written by Access's own engine.
//!
//! `scripts/make_access_fixtures.ps1` builds the files and, through Access, the JSON
//! with what each table holds. The expected values therefore never come from the
//! importer or the library it uses.

use databasecraft_store::access_import::{import_access, ImportReport, IssueLevel};
use databasecraft_store::DatabaseStore;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/access")
        .join(name)
}

struct Target(PathBuf);

impl Target {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("dbcraft-access-{}-{name}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        Self(path)
    }
}

impl Drop for Target {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// `got` from SQLite against `want` from Access.
fn same(got: &Value, want: &Value) -> bool {
    match want {
        Value::String(s) if s.starts_with("dec:") => {
            let want = &s[4..];
            match got {
                Value::String(g) => trim(g) == trim(want),
                other => other.as_f64() == want.parse::<f64>().ok(),
            }
        }
        Value::String(s) if s.starts_with("{guid ") => {
            got.as_str() == Some(s[6..].trim_end_matches('}').to_string() + "}").as_deref()
        }
        Value::Number(n) => got.as_f64() == n.as_f64(),
        other => got == other,
    }
}

fn trim(decimal: &str) -> &str {
    if decimal.contains('.') {
        decimal.trim_end_matches('0').trim_end_matches('.')
    } else {
        decimal
    }
}

/// Every row and column Access reported is in the store, and nothing else.
fn compare_with_access(store: &DatabaseStore, reference: &str) -> TestResult {
    let tables: Value = serde_json::from_str(&std::fs::read_to_string(fixture(reference))?)?;
    let tables = tables.as_object().ok_or("reference is not an object")?;
    assert!(!tables.is_empty());
    for (table, data) in tables {
        let columns: Vec<String> = serde_json::from_value(data["columns"].clone())?;
        let select: Vec<String> = columns
            .iter()
            .map(|c| {
                let c = c.replace('"', "\"\"");
                format!(
                    "CASE typeof(\"{c}\") WHEN 'blob' THEN 'hex:' || hex(\"{c}\") ELSE \"{c}\" END"
                )
            })
            .collect();
        let got = store.query(&format!(
            "SELECT {} FROM \"{table}\" ORDER BY rowid",
            select.join(", ")
        ))?;
        let empty = Vec::new();
        let want = data["rows"].as_array().unwrap_or(&empty);
        assert_eq!(got.rows.len(), want.len(), "{table}: row count");
        // Neither side promises an order, so match rows as sets by first unmatched.
        let mut left: Vec<&Value> = want.iter().collect();
        for row in &got.rows {
            let hit = left.iter().position(|w| {
                w.as_array()
                    .is_some_and(|w| w.iter().zip(row).all(|(w, g)| same(g, w)))
            });
            let hit = hit.ok_or_else(|| format!("{table}: Access has no row {row:?}"))?;
            left.remove(hit);
        }
    }
    Ok(())
}

fn has_issue(report: &ImportReport, level: IssueLevel, object: &str, text: &str) -> bool {
    report
        .issues
        .iter()
        .any(|i| i.level == level && i.object == object && i.message.contains(text))
}

fn check_core(store: &DatabaseStore, report: &ImportReport) -> TestResult {
    let errors: Vec<_> = report
        .issues
        .iter()
        .filter(|i| i.level == IssueLevel::Error)
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(report.relationships, 2);

    let orders = store.table_schema("Bestellungen")?;
    assert!(orders.columns.iter().any(|c| c.name == "ID" && c.pk));
    assert!(orders
        .foreign_keys
        .iter()
        .any(|f| f.table == "Kunden" && f.from == "KundenCode" && f.to == "Code"));
    let customers = store.table_schema("Kunden")?;
    assert!(customers
        .columns
        .iter()
        .any(|c| c.name == "Firma" && c.notnull));

    // 922337203685477.5807 does not fit a float, so the column keeps text.
    assert!(has_issue(
        report,
        IssueLevel::Changed,
        "Bestellungen.Betrag",
        "stored as text"
    ));
    let money = store.query("SELECT Betrag FROM Bestellungen WHERE ID = 3")?;
    assert_eq!(money.rows[0][0], json!("922337203685477.5807"));

    let index = store.query(
        "SELECT name FROM sqlite_master WHERE type = 'index' AND tbl_name = 'Bestellungen' AND sql LIKE '%(\"KundenCode\")%'",
    )?;
    assert_eq!(index.rows.len(), 1, "index for the relationship");

    // The relationship matched 'graz1' to 'GRAZ1' in Access and still does.
    let diagnosis = store.diagnose()?;
    assert!(diagnosis.is_healthy, "{diagnosis:?}");
    let join = store.query(
        "SELECT k.Ort FROM Bestellungen b JOIN Kunden k ON b.KundenCode = k.Code WHERE b.ID = 1",
    )?;
    assert_eq!(join.rows, vec![vec![json!("Graz")]]);
    assert!(
        store
            .execute("INSERT INTO Kunden (Code, Firma) VALUES ('wien1', 'doppelt')")
            .is_err(),
        "a key that differs only in case is a duplicate in Access"
    );

    // Delete rules: SET NULL on the order, CASCADE on its items.
    store.execute("DELETE FROM Kunden WHERE Code = 'WIEN1'")?;
    let q = store.query("SELECT KundenCode FROM Bestellungen WHERE ID = 2")?;
    assert_eq!(q.rows[0][0], Value::Null);
    store.execute("DELETE FROM Bestellungen WHERE ID = 1")?;
    let q = store.query("SELECT COUNT(*) FROM \"Order Items\" WHERE BestellID = 1")?;
    assert_eq!(q.rows[0][0], json!(0));

    assert!(has_issue(
        report,
        IssueLevel::Skipped,
        "NurNotiz",
        "does not enforce"
    ));
    let (stored, legacy) = store.access_import()?.ok_or("no stored report")?;
    assert_eq!(&stored, report);
    let query = legacy
        .iter()
        .find(|o| o.kind == "query" && o.name == "Offene Bestellungen")
        .ok_or("saved query missing")?;
    assert!(query.content.contains("INNER JOIN"), "{}", query.content);
    assert!(query.content.contains("IIf("), "{}", query.content);
    assert!(
        !store
            .list_tables()?
            .iter()
            .any(|t| t.starts_with("_dbcraft")),
        "the legacy table is internal"
    );
    Ok(())
}

#[test]
fn access_2000_file_matches_what_access_reads() -> TestResult {
    let target = Target::new("jet4.dbcraft");
    let before = std::fs::read(fixture("jet4.mdb"))?;
    let report = import_access(&fixture("jet4.mdb"), &target.0, None)?;
    assert_eq!(
        before,
        std::fs::read(fixture("jet4.mdb"))?,
        "source changed"
    );
    let store = DatabaseStore::open_existing(&target.0)?;
    compare_with_access(&store, "jet4.json")?;
    check_core(&store, &report)
}

#[test]
fn accdb_with_modern_columns_matches_what_access_reads() -> TestResult {
    let target = Target::new("types.dbcraft");
    let report = import_access(&fixture("types.accdb"), &target.0, None)?;
    let store = DatabaseStore::open_existing(&target.0)?;
    compare_with_access(&store, "types.json")?;

    let q = store.query("SELECT Tags FROM Extras ORDER BY ID")?;
    assert_eq!(q.rows[0][0], json!("[\"rot\",\"grün\"]"));
    assert_eq!(q.rows[1][0], Value::Null);
    let q = store.query(
        "SELECT a.file_name, CAST(a.data AS TEXT) FROM Extras e JOIN Extras_Anhang a ON a.attachment_id = e.Anhang WHERE e.ID = 1",
    )?;
    assert_eq!(
        q.rows,
        vec![vec![json!("notiz.txt"), json!("Anhang aus Access\n")]]
    );

    // Defaults work for new rows.
    store.execute("INSERT INTO Extras (Preis) VALUES (1)")?;
    let q = store.query("SELECT Menge, Land, Angelegt IS NOT NULL FROM Extras WHERE Preis = 1")?;
    assert_eq!(q.rows[0], vec![json!(5), json!("Österreich"), json!(1)]);

    assert!(has_issue(
        &report,
        IssueLevel::Changed,
        "Extras.Summe",
        "[Menge]*[Preis]"
    ));
    assert!(has_issue(
        &report,
        IssueLevel::Skipped,
        "Extras.Preis",
        ">=0"
    ));
    assert_eq!(report.linked_tables.len(), 1, "{:?}", report.linked_tables);
    assert_eq!(report.linked_tables[0].source_table, "Lager");
    assert!(report.linked_tables[0].source.ends_with("backend.accdb"));
    check_core(&store, &report)
}

#[test]
fn password_is_asked_for_and_checked() -> TestResult {
    let target = Target::new("password.dbcraft");
    for (password, needle) in [
        (None, "password is needed"),
        (Some("falsch"), "wrong password"),
    ] {
        let err = import_access(&fixture("password.accdb"), &target.0, password)
            .err()
            .ok_or("opened without the right password")?;
        assert!(err.to_string().contains(needle), "{err}");
        assert!(!target.0.exists(), "no target file after a refusal");
    }
    let report = import_access(&fixture("password.accdb"), &target.0, Some("fixture"))?;
    let store = DatabaseStore::open_existing(&target.0)?;
    compare_with_access(&store, "password.json")?;
    assert!(!serde_json::to_string(&report)?.contains("\"fixture\""));
    Ok(())
}

#[test]
fn an_existing_target_is_never_touched() -> TestResult {
    let target = Target::new("existing.dbcraft");
    std::fs::write(&target.0, "mine")?;
    assert!(import_access(&fixture("jet4.mdb"), &target.0, None).is_err());
    assert_eq!(std::fs::read_to_string(&target.0)?, "mine");
    Ok(())
}

#[test]
fn a_broken_file_leaves_no_target() -> TestResult {
    let bad = Target::new("bad.accdb");
    let target = Target::new("bad.dbcraft");
    // A real file cut short: the header is fine, the pages behind it are missing.
    let bytes = std::fs::read(fixture("types.accdb"))?;
    std::fs::write(&bad.0, &bytes[..4096 * 4])?;
    assert!(import_access(&bad.0, &target.0, None).is_err());
    assert!(!target.0.exists());
    std::fs::write(&bad.0, "not an Access file at all")?;
    assert!(import_access(&bad.0, &target.0, None).is_err());
    assert!(!target.0.exists());
    Ok(())
}

#[test]
fn vba_source_is_kept_and_forms_are_named() -> TestResult {
    let target = Target::new("vba.dbcraft");
    let report = import_access(&fixture("vba.accdb"), &target.0, None)?;
    assert_eq!(report.modules, ["modPreise"]);
    assert_eq!(report.forms, ["Form1"]);
    assert_eq!(report.issues, []);
    let store = DatabaseStore::open_existing(&target.0)?;
    let (_, legacy) = store.access_import()?.ok_or("no stored report")?;
    let module = legacy
        .iter()
        .find(|o| o.kind == "module")
        .ok_or("no module")?;
    assert!(module.content.contains("Mehrwertsteuer für Betrag"));
    assert!(module.content.contains("Brutto = Netto * 1.2"));
    Ok(())
}
