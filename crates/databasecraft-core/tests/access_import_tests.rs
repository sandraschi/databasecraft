//! The MCP tool `db_import_access`: report as JSON, open database untouched.

use databasecraft_core::tools::call_tool;
use databasecraft_store::DatabaseStore;
use serde_json::json;

#[test]
fn import_access_tool_reports_and_refuses() -> Result<(), Box<dyn std::error::Error>> {
    let rt = tokio::runtime::Runtime::new()?;
    let store = DatabaseStore::open_in_memory()?;
    let source = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../databasecraft-store/tests/fixtures/access/password.accdb"
    );
    let target = std::env::temp_dir().join(format!("dbcraft-tool-{}.dbcraft", std::process::id()));
    let _ = std::fs::remove_file(&target);
    let before = store.list_tables()?;

    let args = json!({ "path": source, "target": target });
    let refused = call_tool(&rt, &store, "db_import_access", &args);
    assert_ne!(refused["success"], true, "{refused}");
    assert!(refused.to_string().contains("password is needed"));

    let args = json!({ "path": source, "target": target, "password": "fixture" });
    let done = call_tool(&rt, &store, "db_import_access", &args);
    assert_eq!(done["success"], true, "{done}");
    assert_eq!(
        done["report"]["tables"],
        json!([{ "name": "Geheim", "rows": 1 }])
    );
    assert_eq!(store.list_tables()?, before);

    let again = call_tool(&rt, &store, "db_import_access", &args);
    assert_ne!(again["success"], true, "an existing target is refused");
    std::fs::remove_file(&target)?;
    Ok(())
}
