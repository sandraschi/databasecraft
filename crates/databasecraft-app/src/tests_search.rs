//! Search view, driven by real clicks: search all tables, then index one table
//! and see the same hits come from the index.

use super::*;
use crate::tests_doctor::{last_text_rect, Harness};
use databasecraft_core::i18n;

#[test]
fn test_search_view_scans_then_uses_index() -> Result<(), Box<dyn std::error::Error>> {
    i18n::set_active(i18n::Lang::En);
    let store = Arc::new(DatabaseStore::open_in_memory()?);
    store.execute(
        "CREATE TABLE customers (id INTEGER PRIMARY KEY, name TEXT, city TEXT);
         INSERT INTO customers VALUES (1, 'Jörg Müller', 'Graz'), (2, 'Anna', 'Wien');
         CREATE TABLE notes (id INTEGER PRIMARY KEY, body TEXT);
         INSERT INTO notes VALUES (1, 'call Müller about the invoice');",
    )?;
    let rt = Arc::new(tokio::runtime::Runtime::new()?);
    let mut app = gui::DatabaseCraftGui::new(store, rt);
    app.refresh_tables();
    app.search_text = "müller".into();
    let mut shell = craft_biz_ui::app::Shell::new(app, None);
    shell.set_lang("en");
    shell.set_view(crate::suite::view_of(gui::ActiveTab::Search));
    let mut h = Harness {
        ctx: egui::Context::default(),
        shell,
    };

    let out = h.click("Search")?;
    for text in [
        "customers",
        "notes",
        "Jörg [Müller]",
        "call [Müller] about the invoice",
    ] {
        assert!(last_text_rect(&out, text).is_some(), "not painted: {text}");
    }
    assert_eq!(
        h.shell
            .app
            .search_result
            .as_ref()
            .map(|r| r["total_hits"].clone()),
        Some(serde_json::json!(2))
    );

    // Index "notes" (the last scanned group's button), then the hit comes from the index.
    h.click("Index for faster search")?;
    let res = h.shell.app.search_result.clone().ok_or("no result")?;
    let methods: Vec<(String, String)> = res["results"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|g| {
            (
                g["table"].as_str().unwrap_or("").into(),
                g["method"].as_str().unwrap_or("").into(),
            )
        })
        .collect();
    assert!(
        methods.contains(&("notes".into(), "index".into())),
        "{methods:?}"
    );
    let out = h.settle();
    assert!(last_text_rect(&out, "(search index)").is_some());
    assert!(
        h.shell.app.status_message.contains("Indexed notes"),
        "{}",
        h.shell.app.status_message
    );

    // Remove it again: back to scanning.
    h.click("Remove index")?;
    let res = h.shell.app.search_result.clone().ok_or("no result")?;
    assert!(
        res["results"]
            .as_array()
            .into_iter()
            .flatten()
            .all(|g| g["method"] == "scan"),
        "{res}"
    );
    Ok(())
}
