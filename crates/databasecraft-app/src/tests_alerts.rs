//! Alerts view: the cards show what the watchdog measured.

use super::tests_doctor::Harness;
use super::*;

type Res = Result<(), Box<dyn std::error::Error>>;

/// Scan `store` and return every text the Alerts view paints afterwards.
fn painted_after_scan(store: DatabaseStore) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    databasecraft_core::i18n::set_active(databasecraft_core::i18n::Lang::En);
    let rt = Arc::new(tokio::runtime::Runtime::new()?);
    let mut app = gui::DatabaseCraftGui::new(Arc::new(store), rt);
    app.persist_recents = false;
    app.run_watchdog_check();
    let mut shell = craft_biz_ui::app::Shell::new(app, None);
    shell.set_lang("en");
    shell.set_view(crate::suite::view_of(gui::ActiveTab::Alerts));
    let mut h = Harness {
        ctx: egui::Context::default(),
        shell,
    };
    let mut out = h.frame(vec![]);
    for _ in 0..3 {
        out = h.frame(vec![]);
    }
    Ok(out
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::epaint::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect())
}

#[test]
fn the_cards_show_the_figures_of_a_file_database() -> Res {
    let path =
        std::env::temp_dir().join(format!("dbcraft-alerts-{}.dbcraft", uuid::Uuid::new_v4()));
    let store = DatabaseStore::open(&path)?;
    store.execute("CREATE TABLE t (b BLOB); INSERT INTO t VALUES (zeroblob(2000000));")?;
    let painted = painted_after_scan(store);
    for end in ["", "-wal", "-shm"] {
        let mut file = path.clone().into_os_string();
        file.push(end);
        let _ = std::fs::remove_file(file);
    }
    let painted = painted?;
    let shows = |start: &str| painted.iter().any(|t| t.starts_with(start));
    assert!(shows("DB Size: "), "{painted:?}");
    assert!(shows("WAL Size: "));
    assert!(shows("Free disk space: "));
    assert!(!shows("Not available"));
    // Each watched table with its own limit.
    assert!(shows("system_config: 0 mut/min (limit 1)"), "{painted:?}");
    assert!(painted.iter().any(|t| t.ends_with("mut/min (limit 5)")));
    Ok(())
}

#[test]
fn an_in_memory_database_shows_not_available() -> Res {
    let painted = painted_after_scan(DatabaseStore::open_in_memory()?)?;
    assert!(painted.iter().any(|t| t == "Not available"), "{painted:?}");
    assert!(!painted.iter().any(|t| t.starts_with("DB Size: ")));
    Ok(())
}
