//! Access import through the dialog: a wrong password shows the reason, the right one
//! imports, opens the new database and shows the report.

use super::*;
use crate::tests_doctor::{last_text_rect, Harness};
use databasecraft_core::i18n;
use std::path::Path;
use std::time::{Duration, Instant};

fn wait_for_import(h: &mut Harness) -> Result<egui::FullOutput, String> {
    let start = Instant::now();
    while h.shell.app.access.pending.is_some() {
        if start.elapsed() > Duration::from_secs(60) {
            return Err("import did not finish".into());
        }
        std::thread::sleep(Duration::from_millis(20));
        h.settle();
    }
    Ok(h.settle())
}

#[test]
fn test_access_import_dialog() -> Result<(), Box<dyn std::error::Error>> {
    i18n::set_active(i18n::Lang::En);
    let dir = std::env::temp_dir().join(format!("dbcraft-access-gui-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let fixtures =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../databasecraft-store/tests/fixtures/access");
    for f in ["password.accdb", "types.accdb"] {
        std::fs::copy(fixtures.join(f), dir.join(f))?;
    }

    let store = Arc::new(DatabaseStore::open_in_memory()?);
    let rt = Arc::new(tokio::runtime::Runtime::new()?);
    let mut app = gui::DatabaseCraftGui::new(store, rt);
    app.persist_recents = false;
    app.access.open = true;
    app.set_access_source(&dir.join("password.accdb"));
    app.access.password = "falsch".into();
    let mut shell = craft_biz_ui::app::Shell::new(app, None);
    shell.set_lang("en");
    let mut h = Harness {
        ctx: egui::Context::default(),
        shell,
    };

    h.click("Import")?;
    let out = wait_for_import(&mut h)?;
    let error = h.shell.app.access.error.clone().unwrap_or_default();
    assert!(error.contains("wrong password"), "{error}");
    assert!(last_text_rect(&out, &error).is_some(), "error not shown");
    assert!(!dir.join("password.dbcraft").exists());

    h.shell.app.access.password = "fixture".into();
    h.click("Import")?;
    let out = wait_for_import(&mut h)?;
    assert_eq!(h.shell.app.access.error, None);
    assert_eq!(h.shell.app.tables, ["Geheim"], "the new database is open");
    assert!(h.shell.app.access.password.is_empty(), "password kept");
    assert!(last_text_rect(&out, "Imported: 1 table, 1 row, 0 relationships").is_some());

    // A file with everything in it: the report names what did not carry over.
    h.shell.app.access.open = true;
    h.shell.app.access.report_open = false;
    h.shell.app.set_access_source(&dir.join("types.accdb"));
    h.click("Import")?;
    let out = wait_for_import(&mut h)?;
    for text in ["Not imported", "Imported in a changed form"] {
        assert!(last_text_rect(&out, text).is_some(), "'{text}' not shown");
    }
    // The report is part of the file: it can be opened again later.
    h.shell.app.access.report = None;
    h.shell.app.access.report_open = false;
    h.shell.app.show_access_report();
    assert!(h.shell.app.access.report_open);
    let queries = h.shell.app.access.report.as_ref().map(|(_, l)| l.len());
    assert_eq!(queries, Some(2));

    h.shell.app.new_in_memory_database()?;
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}
