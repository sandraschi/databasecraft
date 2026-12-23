//! History view: says so on SQLite; on a live Doltgres server, driven by real clicks
//! from a commit to the author of a cell, and committing only after a yes.

use super::*;
use crate::tests_doctor::{last_text_rect, Harness};
use databasecraft_core::{history, i18n};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn open(app: gui::DatabaseCraftGui) -> Harness {
    i18n::set_active(i18n::Lang::En);
    let mut shell = craft_biz_ui::app::Shell::new(app, None);
    shell.set_lang("en");
    shell.set_view(crate::suite::view_of(gui::ActiveTab::History));
    Harness {
        ctx: egui::Context::default(),
        shell,
    }
}

fn app() -> Result<gui::DatabaseCraftGui, Box<dyn std::error::Error>> {
    let store = Arc::new(DatabaseStore::open_in_memory()?);
    let rt = Arc::new(tokio::runtime::Runtime::new()?);
    let mut app = gui::DatabaseCraftGui::new(store, rt);
    app.persist_recents = false;
    Ok(app)
}

#[test]
fn test_history_view_without_history() -> TestResult {
    let mut h = open(app()?);
    let out = h.settle();
    let says = "The open database keeps no history. Connect to a Doltgres server with File > Connect to PostgreSQL / Doltgres.";
    assert!(last_text_rect(&out, says).is_some());
    assert!(last_text_rect(&out, "Refresh").is_none());
    Ok(())
}

/// Live: DATABASECRAFT_TEST_DOLTGRES_URL, a throwaway server. Run with `-- --ignored`.
#[test]
#[ignore]
fn test_history_view_live() -> TestResult {
    let url = std::env::var("DATABASECRAFT_TEST_DOLTGRES_URL")?;
    let setup = DatabaseStore::connect_postgres(&url)?;
    let _ = setup.query("SELECT dolt_branch('-D', 'dbc_gui')");
    setup.query("SELECT dolt_branch('dbc_gui')")?;
    history::switch_branch(&setup, "dbc_gui")?;
    setup.execute("CREATE TABLE dbc_gui (id INT PRIMARY KEY, ort TEXT, name TEXT)")?;
    setup.execute("INSERT INTO dbc_gui VALUES (1, 'Graz', 'Anna')")?;
    setup.query(
        "SELECT dolt_commit('-A', '-m', 'new list', '--author', 'Anna <anna@example.com>')",
    )?;
    setup.execute("UPDATE dbc_gui SET ort = 'Wien'")?;
    setup.query(
        "SELECT dolt_commit('-A', '-m', 'moved to Wien', '--author', 'Bert <bert@example.com>')",
    )?;

    let mut app = app()?;
    app.connect_postgres(&url)?;
    history::switch_branch(&app.store, "dbc_gui")?;
    app.refresh_tables();
    let mut h = open(app);

    h.click("moved to Wien")?;
    h.click("dbc_gui")?;
    let out = h.settle();
    assert!(last_text_rect(&out, "ort: Graz \u{2192} Wien").is_some());
    let out = h.click("Who changed this row?")?;
    assert!(last_text_rect(&out, "Last changed by").is_some());
    let gui::view_history::Detail::Row(row) = &h.shell.app.history.detail else {
        return Err("no row history".into());
    };
    let authors: Vec<&str> = row["cells"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c["commit"]["author"].as_str())
        .collect();
    assert_eq!(authors, ["Anna", "Anna", "Bert"], "{row}");

    // An uncommitted change: Commit... asks, Cancel keeps it open, yes commits.
    setup.execute("UPDATE dbc_gui SET name = 'Anna B'")?;
    h.click("Refresh")?;
    h.shell.app.history.message = "her new name".into();
    h.click("Commit...")?;
    h.click("Cancel")?;
    let log = |h: &Harness| h.shell.app.history.log["commits"][0]["message"].clone();
    assert_eq!(log(&h), "moved to Wien");
    h.click("Commit...")?;
    h.click("Yes, commit")?;
    let out = h.settle();
    assert_eq!(log(&h), "her new name");
    assert!(last_text_rect(&out, "Everything is committed.").is_some());

    h.shell.app.history.as_of_table = Some("dbc_gui".into());
    h.shell.app.history.as_of_at = "HEAD~2".into();
    let out = h.click("Show table")?;
    assert!(last_text_rect(&out, "Graz").is_some());

    // A wrong commit is an error on the page, not an empty table.
    h.shell.app.history.as_of_at = "nixda".into();
    h.click("Show table")?;
    assert!(h.shell.app.history.error.is_some());

    history::switch_branch(&setup, "main")?;
    history::switch_branch(&h.shell.app.store, "main")?;
    setup.query("SELECT dolt_branch('-D', 'dbc_gui')")?;
    Ok(())
}
