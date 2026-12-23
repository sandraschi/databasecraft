//! Saved connections: save the open file, Check all, Open and Remove by real
//! clicks; the list survives in its file; passwords are never written.

use super::*;
use crate::connections::{self, SavedConnection, Target};
use crate::tests_doctor::{last_text_rect, Harness};
use databasecraft_core::i18n;

/// Every place `label` was painted, top to bottom.
fn text_rects(out: &egui::FullOutput, label: &str) -> Vec<egui::Rect> {
    let mut v: Vec<egui::Rect> = out
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::epaint::Shape::Text(t) if t.galley.text() == label => {
                Some(t.galley.rect.translate(t.pos.to_vec2()))
            }
            _ => None,
        })
        .collect();
    v.sort_by(|a, b| a.center().y.total_cmp(&b.center().y));
    v
}

/// Click the button `label` in the grid row whose name is `row`.
fn click_in_row(h: &mut Harness, row: &str, label: &str) -> Result<egui::FullOutput, String> {
    let out = h.settle();
    let y = last_text_rect(&out, row)
        .ok_or_else(|| format!("row '{row}' not painted"))?
        .center()
        .y;
    let p = text_rects(&out, label)
        .into_iter()
        .min_by(|a, b| {
            (a.center().y - y)
                .abs()
                .total_cmp(&(b.center().y - y).abs())
        })
        .ok_or_else(|| format!("'{label}' not painted"))?
        .center();
    h.frame(vec![egui::Event::PointerMoved(p)]);
    let press = |pressed| egui::Event::PointerButton {
        pos: p,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    h.frame(vec![press(true), press(false)]);
    Ok(h.settle())
}

#[test]
fn test_saved_connections_save_check_open_remove() -> Result<(), Box<dyn std::error::Error>> {
    i18n::set_active(i18n::Lang::En);
    let dir = std::env::temp_dir().join(format!("dbcraft-saved-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    let alpha = dir.join("alpha.dbcraft");
    let beta = dir.join("beta.dbcraft");
    {
        let a = DatabaseStore::open(&alpha)?;
        a.execute("CREATE TABLE t1 (id INTEGER PRIMARY KEY); CREATE TABLE t2 (id INTEGER);")?;
        let b = DatabaseStore::open(&beta)?;
        b.execute(
            "CREATE TABLE parent (id INTEGER PRIMARY KEY);
             CREATE TABLE child (id INTEGER PRIMARY KEY, pid INTEGER REFERENCES parent(id));
             PRAGMA foreign_keys = OFF;
             INSERT INTO child VALUES (1, 99);
             PRAGMA foreign_keys = ON;",
        )?;
    }
    let list_file = dir.join("connections.json");

    let store = Arc::new(DatabaseStore::open_in_memory()?);
    let rt = Arc::new(tokio::runtime::Runtime::new()?);
    let mut app = gui::DatabaseCraftGui::new(store, rt);
    app.connections_file = Some(list_file.clone());

    // An in-memory database cannot be saved; an opened file can.
    assert!(app.save_current_connection("Scratch").is_err());
    app.open_database_file(&alpha)?;
    app.save_current_connection("Alpha")?;
    let beta_path = gui::display_path(&std::fs::canonicalize(&beta)?);
    connections::upsert(
        &mut app.saved_connections,
        SavedConnection {
            name: "Beta".into(),
            target: Target::Sqlite {
                path: beta_path.clone(),
            },
        },
    );
    connections::upsert(
        &mut app.saved_connections,
        SavedConnection {
            name: "Gone".into(),
            target: Target::Sqlite {
                path: dir.join("gone.dbcraft").display().to_string(),
            },
        },
    );
    connections::upsert(
        &mut app.saved_connections,
        SavedConnection {
            name: "Warehouse".into(),
            target: Target::Server {
                host: "db.example.invalid".into(),
                port: "5432".into(),
                database: "dw".into(),
                user: "report".into(),
                tls: "require".into(),
                ca_file: String::new(),
            },
        },
    );
    assert_eq!(
        connections::load_from(&list_file).len(),
        1,
        "Save did not write the list"
    );

    let mut shell = craft_biz_ui::app::Shell::new(app, None);
    shell.set_lang("en");
    shell.set_view(crate::suite::view_of(gui::ActiveTab::Connections));
    let mut h = Harness {
        ctx: egui::Context::default(),
        shell,
    };
    let out = h.settle();
    assert!(
        last_text_rect(&out, "(open)").is_some(),
        "the open file is not marked"
    );

    // Check the three files (the server is checked on its own row: no network here).
    for name in ["Alpha", "Beta", "Gone"] {
        click_in_row(&mut h, name, "Check")?;
    }
    let out = h.settle();
    assert!(last_text_rect(&out, "✓ 2 tables, no problems").is_some());
    assert!(last_text_rect(&out, "✓ 2 tables, 1 broken row").is_some());
    assert!(last_text_rect(&out, "✗ file not found").is_some());

    // Open Beta from its row.
    click_in_row(&mut h, "Beta", "Open")?;
    assert_eq!(
        h.shell.app.current_target,
        Some(Target::Sqlite { path: beta_path })
    );
    assert!(h.shell.app.tables.iter().any(|t| t == "child"));

    // A server opens the Connect dialog filled in, never with a password.
    h.shell.app.pg_password = "left over".into();
    click_in_row(&mut h, "Warehouse", "Open")?;
    assert!(h.shell.app.pg_dialog_open);
    assert_eq!(h.shell.app.pg_host, "db.example.invalid");
    assert_eq!(h.shell.app.pg_user, "report");
    assert_eq!(h.shell.app.pg_tls, "require");
    assert!(h.shell.app.pg_password.is_empty());
    // The saved encryption setting shows, and picking another one reaches the connection.
    assert!(last_text_rect(&h.settle(), "CA certificate file").is_none());
    h.click("Always")?;
    h.settle();
    h.click("Always, and check the certificate")?;
    assert!(last_text_rect(&h.settle(), "CA certificate file").is_some());
    h.shell.app.pg_ca_file = "C:/my certs/ca.pem".into();
    let conn = h.shell.app.pg_connection_string();
    assert!(
        conn.ends_with("sslmode='verify-full' sslrootcert='C:/my certs/ca.pem'"),
        "{conn}"
    );
    h.shell.app.pg_dialog_open = false;

    // Remove the missing entry: the list file follows, the other files stay.
    click_in_row(&mut h, "Gone", "Remove")?;
    let saved = connections::load_from(&list_file);
    assert_eq!(
        saved.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
        ["Alpha", "Beta", "Warehouse"]
    );
    assert!(alpha.is_file() && beta.is_file());
    assert!(!std::fs::read_to_string(&list_file)?
        .to_lowercase()
        .contains("password"));

    drop(h);
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}
