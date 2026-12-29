//! No text may bypass the translation catalog. Every view, dialog and panel is
//! drawn with real data in the pseudo-locale, where catalog text sits inside
//! `[!! !!]`. Whatever is painted without the marks was never translatable.

use super::*;
use crate::connections::{self, SavedConnection, Target};
use crate::gui::view_history::Detail;
use crate::gui::{ActiveTab, AiSubTab, DatabaseCraftGui};
use craft_biz_ui::app::{Frame, SuiteApp};
use craft_biz_ui::menu::{Item, Kind};
use databasecraft_core::canvas::{AggFunc, FilterOp};
use databasecraft_core::i18n::{self, Lang};
use databasecraft_core::notifications::{
    CraftNotification, NotificationBus, NotificationCategory, NotificationSeverity,
};
use databasecraft_store::access_import::{
    ImportIssue, ImportReport, ImportedTable, IssueLevel, LegacyObject, LinkedTable,
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

type Res = Result<(), Box<dyn std::error::Error>>;

/// Drop every `[!! ... !!]` span (they nest when a translated text is
/// inserted into another one).
fn outside_marks(s: &str) -> String {
    let (mut depth, mut out, mut rest) = (0usize, String::new(), s);
    while let Some(c) = rest.chars().next() {
        if let Some(r) = rest.strip_prefix("[!!") {
            depth += 1;
            rest = r;
        } else if let Some(r) = rest.strip_prefix("!!]") {
            depth = depth.saturating_sub(1);
            rest = r;
        } else {
            if depth == 0 {
                out.push(c);
            }
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

fn words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_ascii_alphabetic())
        .filter(|w| w.len() >= 3)
        .map(str::to_lowercase)
        .collect()
}

/// Every word that is data, SQL or a name: it stays as it is in any language.
fn data_words(app: &DatabaseCraftGui) -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    let mut add = |s: &str| set.extend(words(s));
    let schema = app
        .runtime
        .block_on(dispatch(Command::SchemaInspect { table: None }, &app.store));
    add(&schema.to_string());
    for t in &app.tables {
        add(t);
        let sql = format!("SELECT * FROM \"{t}\"");
        let rows = app
            .runtime
            .block_on(dispatch(Command::Query { sql }, &app.store));
        add(&rows.to_string());
    }
    // SQL and its types, engines, formats, products and units.
    add(
        "select from where limit offset order group count sum avg min max join left null \
         integer text real blob primary key foreign true false asc desc distinct like and not \
         json_group_array json_object coalesce create table index virtual using fts vec \
         sqlite sqlite_master postgres postgresql doltgres ollama databasecraft deckcraft \
         designcraft wordcraft gridcraft deck csv json sql ssl sslmode pem http localhost \
         password user host port dbcraft accdb mdb head main yyyy path data values insert into \
         update delete set unique pragma url memory rrf bm auto llm deepseek qwen",
    );
    // Sample input and default names, which the user overwrites.
    add(
        "obsidian headphones find products customers with price limit nowhere zzzzz \
         imported_data computed_val total_value total_freight salvaged_database pdfcraft \
         sample studio monitor hbg",
    );
    set
}

/// Every label of the menus the app adds, and of the sidebar.
fn collect_menus(app: &DatabaseCraftGui, found: &mut BTreeMap<String, String>) {
    fn walk(items: &[Item], into: &mut Vec<String>) {
        for i in items {
            into.push(i.label.clone());
            into.extend(i.hint.clone());
            if let Kind::Submenu(sub) = &i.kind {
                walk(sub, into);
            }
        }
    }
    let known = data_words(app);
    let f = Frame::idle();
    let m = app.menus(&f);
    let mut labels = Vec::new();
    for list in [
        &m.file_new,
        &m.export,
        &m.view,
        &m.window,
        &m.theme,
        &m.help,
    ] {
        walk(list, &mut labels);
    }
    walk(m.save_as.as_slice(), &mut labels);
    for menu in &m.middle {
        labels.push(menu.title.clone());
        walk(&menu.items, &mut labels);
    }
    for n in app.nav(&f) {
        labels.push(n.label);
        labels.extend(n.group);
    }
    assert!(labels.len() > 50, "only {} labels read", labels.len());
    for text in labels {
        let bare = outside_marks(&text);
        if words(&bare).iter().any(|w| !known.contains(w)) {
            found.insert(text, "Menus and sidebar".into());
        }
    }
}

/// Draw `tab` and collect painted text that has words outside the marks.
fn collect(app: &mut DatabaseCraftGui, place: &str, found: &mut BTreeMap<String, String>) {
    let ctx = egui::Context::default();
    // Tall enough that nothing is scrolled out of the picture.
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(2600.0, 6000.0));
    let known = data_words(app);
    for pass in 0..4 {
        let raw = egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |ui| {
            let mut f = Frame::idle();
            app.top_actions(ui, &mut f);
            app.chat_panel(ui);
            let view = crate::suite::view_of(app.active_tab);
            app.view(ui, view, &mut f);
        });
        out.textures_delta.clear();
        if pass < 3 {
            continue;
        }
        fn texts(shape: &egui::Shape, into: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(t) => into.push(t.galley.text().to_string()),
                egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, into)),
                _ => {}
            }
        }
        let mut painted = Vec::new();
        for c in &out.shapes {
            texts(&c.shape, &mut painted);
        }
        painted.push(app.status_info());
        for text in painted {
            // Generated SQL and JSON, which are code in every language.
            let code = ["SELECT\n", "[\n", "{\n"]
                .iter()
                .any(|c| text.starts_with(c));
            let bare = outside_marks(&text);
            if !code && words(&bare).iter().any(|w| !known.contains(w)) {
                found.entry(text).or_insert_with(|| place.to_string());
            }
        }
    }
}

fn app_with(demo: &str) -> Result<DatabaseCraftGui, Box<dyn std::error::Error>> {
    let store = Arc::new(DatabaseStore::open_in_memory()?);
    let rt = Arc::new(tokio::runtime::Runtime::new()?);
    let mut app = DatabaseCraftGui::new(store, rt);
    app.skin.app = String::new();
    app.persist_recents = false;
    app.locale = "en-XA".into();
    app.seed_preset(demo);
    Ok(app)
}

#[test]
fn marks_are_removed() {
    assert_eq!(outside_marks("a [!! b [!! c !!] d !!] e"), "a  e");
    assert_eq!(outside_marks("plain"), "plain");
}

#[test]
fn every_painted_text_comes_from_the_catalog() -> Res {
    i18n::set_active(Lang::Pseudo);
    let mut found = BTreeMap::new();

    // An app where nothing happened yet: empty states and hints.
    let mut app = app_with("northwind")?;
    for tab in crate::suite::TABS {
        app.active_tab = tab;
        collect(&mut app, &format!("{tab:?}, untouched"), &mut found);
    }

    // The same app after everything was used once.
    app.selected_table = Some("customers".into());
    app.load_table_data("customers");
    app.init_canvas_for_table("customers");
    app.sprout_relation("orders", true);
    app.add_canvas_aggregation(
        Some("orders".into()),
        "freight".into(),
        AggFunc::Sum,
        "total_freight".into(),
    );
    app.add_canvas_filter("city".into(), FilterOp::Neq, json!("Nowhere"));
    app.canvas_field_selector_open = true;
    app.canvas_show_sql_drawer = true;
    app.filter_builder_open = true;
    app.save_perspective_open = true;
    app.active_tab = ActiveTab::Canvas;
    collect(&mut app, "Canvas, used", &mut found);

    app.sql_query = "SELECT * FROM customers".into();
    app.execute_sql();
    app.active_tab = ActiveTab::Query;
    app.nlq_engine = "keyword".into();
    app.nlq_prompt = "find customers limit 5".into();
    app.run_nlq_blocking();
    collect(&mut app, "Query, used", &mut found);

    app.search_text = "tokyo".into();
    app.run_text_search();
    app.active_tab = ActiveTab::Search;
    collect(&mut app, "Search, hits", &mut found);
    app.search_text = "zzzzz".into();
    app.run_text_search();
    collect(&mut app, "Search, no hits", &mut found);

    app.run_profiler();
    app.active_tab = ActiveTab::Profiler;
    collect(&mut app, "Profiler, used", &mut found);

    app.dedupe_column = "company_name".into();
    app.dedupe_threshold = 0.1;
    app.run_dedupe();
    app.run_advisor();
    app.run_synthetic();
    app.run_ingest();
    app.active_tab = ActiveTab::AiWorkflows;
    for sub in [
        AiSubTab::Nlq,
        AiSubTab::Dedupe,
        AiSubTab::Synthetic,
        AiSubTab::Advisor,
        AiSubTab::Ingest,
    ] {
        app.ai_subtab = sub;
        collect(&mut app, &format!("AI {sub:?}, used"), &mut found);
    }

    app.rag_text = "alley".into();
    app.run_rag_search();
    app.active_tab = ActiveTab::Rag;
    collect(&mut app, "RAG, used", &mut found);

    app.generate_export();
    app.active_tab = ActiveTab::Export;
    collect(&mut app, "Export, used", &mut found);

    app.load_blueprints();
    app.active_tab = ActiveTab::Constructor;
    collect(&mut app, "Constructor, blueprints", &mut found);
    app.construct_database();
    collect(&mut app, "Constructor, used", &mut found);

    // Doctor: healthy, broken, waiting for confirmation, repaired.
    app.active_tab = ActiveTab::Doctor;
    app.run_diagnostics();
    collect(&mut app, "Doctor, healthy", &mut found);
    for sql in [
        "PRAGMA foreign_keys=OFF",
        "CREATE TABLE eltern (id INTEGER PRIMARY KEY)",
        "CREATE TABLE kinder (id INTEGER PRIMARY KEY, e INTEGER REFERENCES eltern(id))",
        "INSERT INTO kinder VALUES (1, 99)",
    ] {
        app.runtime
            .block_on(dispatch(Command::Query { sql: sql.into() }, &app.store));
    }
    app.refresh_tables();
    app.run_diagnostics();
    app.doctor_confirm = Some("purge_orphans");
    collect(&mut app, "Doctor, broken", &mut found);
    app.doctor_confirm = None;
    app.run_repair("purge_orphans");
    collect(&mut app, "Doctor, repaired", &mut found);

    // Watchdog: one alert of every kind, written by the watchdog itself where
    // a test can cause it.
    app.active_tab = ActiveTab::Alerts;
    app.run_watchdog_check();
    app.runtime.block_on(dispatch(
        Command::Query {
            sql: "INSERT INTO kinder VALUES (2, 98)".into(),
        },
        &app.store,
    ));
    let bus = NotificationBus::new(50);
    for _ in 0..9 {
        bus.record_mutation("employees");
    }
    app.notifications = bus.evaluate_watchdog(&app.store)?;
    assert_eq!(
        app.notifications.len(),
        2,
        "churn and orphan alert expected"
    );
    app.notifications.extend(more_alerts());
    // Entering the view would read the alerts from disk again.
    app.last_shell_view = Some(crate::suite::view_of(ActiveTab::Alerts));
    collect(&mut app, "Alerts, used", &mut found);
    // What a file database shows, with and without a figure for the drive.
    for free in [json!(5_000_000_000_u64), Value::Null] {
        if let Some(check) = &mut app.watchdog_last_check {
            check["disk_stats"] = json!({ "db_bytes": 1, "wal_bytes": 0, "free_bytes": free });
        }
        collect(&mut app, "Alerts, file database", &mut found);
    }

    // Dialogs.
    app.active_tab = ActiveTab::Dashboard;
    app.pg_dialog_open = true;
    app.pg_tls = "verify-full".into();
    app.import_dialog_open = true;
    app.access.open = true;
    collect(&mut app, "Dialogs", &mut found);
    app.pg_dialog_open = false;
    app.import_dialog_open = false;
    app.access.open = false;

    // Results that need a second database, a server or an Access file.
    app.active_tab = ActiveTab::Schema;
    app.schema_diff_result = Some(json!({
        "left": "alley", "right": "tokyo", "identical": false,
        "only_in_left": ["roles"], "only_in_right": ["orders"],
        "changed_tables": [],
    }));
    collect(&mut app, "Schema, compared", &mut found);
    app.active_tab = ActiveTab::Connections;
    for (name, target) in [
        (
            "alley",
            Target::Sqlite {
                path: "alley.dbcraft".into(),
            },
        ),
        (
            "tokyo",
            Target::Server {
                host: "localhost".into(),
                port: "5432".into(),
                database: "alley".into(),
                user: "main".into(),
                tls: "require".into(),
                ca_file: String::new(),
            },
        ),
    ] {
        let one = SavedConnection {
            name: name.into(),
            target,
        };
        connections::upsert(&mut app.saved_connections, one);
    }
    collect(&mut app, "Connections, saved", &mut found);

    app.active_tab = ActiveTab::History;
    app.last_shell_view = Some(crate::suite::view_of(ActiveTab::History));
    app.history.loaded = true;
    app.history.branches = json!({
        "current": "main",
        "branches": [{ "name": "main" }, { "name": "head" }],
        "uncommitted": [{ "table": "orders", "staged": false, "status": "modified" }],
    });
    app.history.log = json!({ "has_more": true, "commits": [{
        "hash": "96bp0hbg12", "author": "main", "date": "2026-12-23T10:00:00Z",
        "message": "main", "refs": "head", "parents": ["77aa"] }] });
    app.history.error = Some(crate::said("no branch named 'main'"));
    app.history.confirm_commit = true;
    let changes = ["added", "removed", "modified"];
    let tables: Vec<_> = changes
        .iter()
        .map(|c| json!({ "table": "orders", "change": c, "schema_change": true }))
        .collect();
    let rows: Vec<_> = changes
        .iter()
        .map(|c| {
            json!({ "key": { "id": 1 }, "change": c,
            "cells": [{ "column": "city", "from": "tokyo", "to": null }] })
        })
        .collect();
    let row = json!({ "table": "orders", "key": { "id": 1 }, "versions": [], "changes": [] });
    for (what, detail) in [
        ("nothing chosen", Detail::None),
        (
            "differences",
            Detail::Diff {
                title: "main".into(),
                tables: json!({ "tables": tables }),
                rows: Some(json!({ "table": "orders", "rows": rows, "has_more": true })),
            },
        ),
        ("one row", Detail::Row(row)),
        (
            "as it was",
            Detail::AsOf(json!({ "table": "orders", "columns": ["id"], "rows": [] })),
        ),
    ] {
        app.history.detail = detail;
        collect(&mut app, &format!("History, {what}"), &mut found);
    }

    app.active_tab = ActiveTab::Dashboard;
    app.access.report_open = true;
    let issue = |level, object: &str, message: &str| ImportIssue {
        level,
        object: object.into(),
        message: message.into(),
    };
    let report = ImportReport {
        source: "alley.accdb".into(),
        target: "alley.dbcraft".into(),
        access_format: "accdb".into(),
        tables: vec![ImportedTable {
            name: "orders".into(),
            rows: 3,
        }],
        relationships: 1,
        indexes: 2,
        linked_tables: vec![LinkedTable {
            name: "roles".into(),
            source: "tokyo.accdb".into(),
            source_table: "roles".into(),
        }],
        queries: vec!["alley".into()],
        modules: vec!["tokyo".into()],
        forms: vec!["alley".into()],
        reports: vec!["alley".into()],
        macros: vec!["alley".into()],
        issues: vec![
            issue(
                IssueLevel::Error,
                "orders",
                "4 damaged rows could not be read",
            ),
            issue(IssueLevel::Changed, "orders.city", "default value: 'tokyo'"),
            issue(
                IssueLevel::Skipped,
                "saved queries",
                "could not be read: no table named 'orders'",
            ),
        ],
    };
    let legacy = LegacyObject {
        kind: "query".into(),
        name: "alley".into(),
        content: "select id from orders".into(),
    };
    app.access.report = Some((report, vec![legacy]));
    collect(&mut app, "Access report", &mut found);
    app.access.report_open = false;
    collect_menus(&app, &mut found);

    // Chat dock.
    app.chat.open = true;
    collect(&mut app, "Chat", &mut found);

    let report: Vec<String> = found.iter().map(|(t, p)| format!("{p}: {t:?}")).collect();
    assert!(
        report.is_empty(),
        "{} painted texts bypass the catalog:\n{}",
        report.len(),
        report.join("\n")
    );
    Ok(())
}

/// Alerts that need a damaged file, a Dolt server or an agent's write.
fn more_alerts() -> Vec<CraftNotification> {
    let alert = |id: &str, category, metrics| CraftNotification {
        id: id.into(),
        timestamp: "0".into(),
        app: "databasecraft".into(),
        severity: NotificationSeverity::Warning,
        category,
        title: "Cell Updated in roles".into(),
        message: "Cell updated in 'city' for row id=1".into(),
        source_entity: Some("table:roles".into()),
        metrics,
        acknowledged: false,
        suggested_action: Some("Open the commit in the History view and check its changes.".into()),
    };
    // Written by the watchdog when a drive or a file reaches its limit.
    let storage = [
        (
            "Low Disk Space: 41.5 MB Free",
            "The drive that holds the database has 41.5 MB free (threshold: 50.0 MB).",
            "Free up space on this drive or move the database to a larger one.",
        ),
        (
            "Large Database File: 114.2 MB",
            "The database file has grown to 114.2 MB (threshold: 100.0 MB).",
            "Run VACUUM to give unused space back, or move old data to another file.",
        ),
        (
            "Large Write-Ahead Log: 40.0 MB",
            "The write-ahead log (WAL) has grown to 40.0 MB (threshold: 32.0 MB).",
            "Close other programs that read this database, then run `PRAGMA wal_checkpoint(TRUNCATE)` in the SQL Console.",
        ),
    ]
    .map(|(title, message, action)| CraftNotification {
        title: title.into(),
        message: message.into(),
        source_entity: None,
        suggested_action: Some(action.into()),
        ..alert(title, NotificationCategory::DiskStarvation, Value::Null)
    });
    let mut alerts = Vec::from(storage);
    alerts.extend([
        alert(
            "a",
            NotificationCategory::IntegrityDegraded,
            json!({ "integrity_errors": ["*** in database main ***"] }),
        ),
        alert(
            "b",
            NotificationCategory::QuiescenceAnomaly,
            json!({ "table": "roles", "commit": {
                "hash": "96bp0hbg", "date": "2026-12-23", "author": "main", "email": "main",
                "message": "main" } }),
        ),
    ]);
    alerts
}

/// The skin controls look their names up at run time, so no macro shows the
/// i18n gate that these rows are needed.
#[test]
fn every_skin_name_is_in_the_catalog() {
    use craft_biz_ui::skins::{BackdropStyle, CardDecorStyle, SkinId};
    let mut names: Vec<&str> = Vec::new();
    for s in SkinId::ALL {
        names.extend([s.label(), s.short_label()]);
    }
    names.extend(CardDecorStyle::ALL.iter().map(|d| d.label()));
    names.extend(BackdropStyle::ALL.iter().map(|b| b.label()));
    for name in names {
        assert!(
            i18n::t(Lang::Pseudo, name).starts_with("[!!"),
            "no row for {name:?}"
        );
    }
}

/// A reworded message in core or store would silently lose its translation:
/// every `core` row must still be found in the source.
#[test]
fn core_rows_match_the_source() -> Res {
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    // The window names the watchdog's overall state.
    let mut source = include_str!("gui/view_alerts.rs").to_string();
    for dir in ["databasecraft-core/src", "databasecraft-store/src"] {
        for file in std::fs::read_dir(crates.join(dir))? {
            let path = file?.path();
            if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("core_text.rs") {
                source.push_str(&std::fs::read_to_string(path)?);
            }
        }
    }
    let flat = source
        .split("\\\n")
        .map(str::trim_start)
        .collect::<String>();
    let flat = flat.replace("\\\"", "\"").to_lowercase();
    let mut lost = Vec::new();
    for row in i18n::SOURCE
        .lines()
        .filter_map(|l| l.strip_prefix("core\t"))
    {
        let key = row.split('\t').next().unwrap_or("").to_lowercase();
        let parts = key.split(['{', '}']).step_by(2);
        if !parts.clone().all(|p| flat.contains(p)) {
            lost.push(key);
        }
    }
    assert!(
        lost.is_empty(),
        "rows without a source text:\n{}",
        lost.join("\n")
    );
    Ok(())
}

/// The translated guides keep the parts the Help Center depends on.
#[test]
fn translated_guides_match_the_english_one() {
    let heads =
        |s: &'static str| -> Vec<&str> { s.lines().filter(|l| l.starts_with("## ")).collect() };
    let english = crate::suite::help_text(Lang::En);
    for lang in Lang::ALL {
        let guide = crate::suite::help_text(lang);
        assert_eq!(heads(guide), heads(english), "{lang:?}");
        assert_eq!(
            guide.matches('`').count(),
            english.matches('`').count(),
            "{lang:?}"
        );
        assert!(!guide.contains(['\u{2013}', '\u{2014}']), "{lang:?}");
        assert!(
            lang == Lang::En || guide != english,
            "{lang:?} is not translated"
        );
    }
}
