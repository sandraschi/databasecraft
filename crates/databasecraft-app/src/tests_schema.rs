//! Schema diff: the open database against another file, through the GUI's
//! dispatch path and the MCP tool, and the result as the Schema view paints it.

use super::*;
use crate::tests_doctor::{last_text_rect, Harness};
use databasecraft_core::i18n;

#[test]
fn test_schema_diff_in_gui_and_mcp() -> Result<(), Box<dyn std::error::Error>> {
    i18n::set_active(i18n::Lang::En);
    let dir = std::env::temp_dir().join(format!("dbcraft-sdiff-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    let other = dir.join("other.dbcraft");
    {
        let o = DatabaseStore::open(&other)?;
        o.execute(
            "CREATE TABLE customers (id INTEGER PRIMARY KEY, name TEXT, email TEXT);
             CREATE TABLE invoices (id INTEGER PRIMARY KEY);",
        )?;
    }
    let other_s = other.display().to_string();

    let store = Arc::new(DatabaseStore::open_in_memory()?);
    store.execute(
        "CREATE TABLE customers (id INTEGER PRIMARY KEY, name TEXT NOT NULL);
         CREATE TABLE legacy (id INTEGER);",
    )?;

    // MCP tool: same engine, JSON out.
    let rt = tokio::runtime::Runtime::new()?;
    let res = databasecraft_core::tools::call_tool(
        &rt,
        &store,
        "db_schema_diff",
        &serde_json::json!({ "other": other_s }),
    );
    let text = res.to_string();
    assert!(
        text.contains("invoices") && text.contains("legacy"),
        "{text}"
    );
    assert!(text.contains("email"), "{text}");
    let missing = databasecraft_core::tools::call_tool(
        &rt,
        &store,
        "db_schema_diff",
        &serde_json::json!({ "other": dir.join("nope.dbcraft").display().to_string() }),
    );
    assert!(!missing.to_string().contains("\"identical\""), "{missing}");

    // GUI: compare, then the Schema view shows it in words.
    let mut app = gui::DatabaseCraftGui::new(store, Arc::new(rt));
    app.compare_schema_with(&other_s);
    assert_eq!(
        app.schema_diff_result
            .as_ref()
            .map(|r| r["identical"].clone()),
        Some(serde_json::json!(false))
    );
    let mut shell = craft_biz_ui::app::Shell::new(app, None);
    shell.set_lang("en");
    shell.set_view(crate::suite::view_of(gui::ActiveTab::Schema));
    let mut h = Harness {
        ctx: egui::Context::default(),
        shell,
    };
    let out = h.settle();
    for text in [
        "Tables only here: legacy",
        "Tables only there: invoices",
        "Table 'customers' differs",
        "Columns only there: email",
        "Column name: here TEXT NOT NULL, there TEXT",
    ] {
        assert!(last_text_rect(&out, text).is_some(), "not painted: {text}");
    }

    // Opening another database drops the stale comparison.
    let _ = h.shell.app.new_in_memory_database();
    assert!(h.shell.app.schema_diff_result.is_none());

    drop(h);
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}
