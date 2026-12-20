//! SQL console result to CSV: the same rows, quoted where needed, BOM first.

use super::*;

#[test]
fn test_query_result_exports_as_csv() -> Result<(), Box<dyn std::error::Error>> {
    let store = Arc::new(DatabaseStore::open_in_memory()?);
    store.execute(
        "CREATE TABLE people (id INTEGER PRIMARY KEY, name TEXT, city TEXT);
         INSERT INTO people VALUES (1, 'Anna', 'Wien'), (2, 'Müller, Jörg', NULL);",
    )?;
    let rt = Arc::new(tokio::runtime::Runtime::new()?);
    let mut app = gui::DatabaseCraftGui::new(store, rt);
    let path = std::env::temp_dir().join(format!("dbcraft-export-{}.csv", std::process::id()));

    app.query_result = None;
    assert!(
        app.export_query_csv_to(&path).is_err(),
        "exported with no result"
    );
    assert!(!path.exists());

    app.sql_query = "SELECT id, name, city FROM people ORDER BY id;".into();
    app.execute_sql();
    assert_eq!(app.export_query_csv_to(&path)?, 2);
    assert_eq!(
        std::fs::read_to_string(&path)?,
        "\u{FEFF}id,name,city\r\n1,Anna,Wien\r\n2,\"Müller, Jörg\",\r\n"
    );
    assert!(app.status_message.contains("2"));

    // A failed query is not exported.
    app.sql_query = "SELECT * FROM no_such_table;".into();
    app.execute_sql();
    assert!(app.export_query_csv_to(&path).is_err());

    std::fs::remove_file(&path)?;
    Ok(())
}
