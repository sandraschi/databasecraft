//! Version history on a real Doltgres server.
//!
//!   DATABASECRAFT_TEST_DOLTGRES_URL=postgres://user:pass@127.0.0.1:PORT/db \
//!     cargo test -p databasecraft-core --test history_tests -- --ignored
//!
//! The live test makes its own branch and tables and removes them again.

use databasecraft_core::history::{commit, run, switch_branch, HistoryQuery};
use databasecraft_core::tools::call_tool;
use databasecraft_store::DatabaseStore;
use serde_json::{json, Value};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn ask(store: &DatabaseStore, query: Value) -> Result<Value, Box<dyn std::error::Error>> {
    Ok(run(store, serde_json::from_value::<HistoryQuery>(query)?)?)
}

#[test]
fn a_database_without_history_says_so() -> TestResult {
    let rt = tokio::runtime::Runtime::new()?;
    let store = DatabaseStore::open_in_memory()?;
    let r = call_tool(&rt, &store, "db_history", &json!({ "op": "log" }));
    assert_eq!(r["success"], false);
    assert!(r.to_string().contains("needs a Doltgres server"), "{r}");
    let r = call_tool(&rt, &store, "db_history", &json!({ "op": "nope" }));
    assert_eq!(r["success"], false, "{r}");
    assert!(commit(&store, "x").is_err());
    assert!(switch_branch(&store, "main").is_err());
    Ok(())
}

/// Commit as somebody, the way other people's work arrives.
fn commit_as(store: &DatabaseStore, who: &str, message: &str) -> TestResult {
    store.query(&format!(
        "SELECT dolt_commit('-A', '-m', '{message}', '--author', '{who} <{who}@example.com>')"
    ))?;
    Ok(())
}

fn author_of(row: &Value, column: &str) -> String {
    row["cells"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|c| c["column"] == column)
        .map_or("no such cell".into(), |c| {
            c["commit"]["author"]
                .as_str()
                .unwrap_or("uncommitted")
                .to_string()
        })
}

#[test]
#[ignore]
fn doltgres_history_end_to_end() -> TestResult {
    let url = std::env::var("DATABASECRAFT_TEST_DOLTGRES_URL")?;
    let store = DatabaseStore::connect_postgres(&url)?;
    let start = ask(&store, json!({ "op": "branches" }))?;
    assert_eq!(
        start["uncommitted"],
        json!([]),
        "the test needs a clean server"
    );
    let home = start["current"]
        .as_str()
        .ok_or("no current branch")?
        .to_string();
    for b in ["dbc_t1", "dbc_t2"] {
        let _ = store.query(&format!("SELECT dolt_branch('-D', '{b}')"));
    }
    store.query("SELECT dolt_branch('dbc_t1')")?;
    switch_branch(&store, "dbc_t1")?;
    let outcome = scenario(&store);
    // Clean up before reporting, whatever happened.
    store.query("SELECT dolt_reset('--hard')")?;
    switch_branch(&store, &home)?;
    for b in ["dbc_t1", "dbc_t2"] {
        let _ = store.query(&format!("SELECT dolt_branch('-D', '{b}')"));
    }
    outcome
}

fn scenario(store: &DatabaseStore) -> TestResult {
    store.execute("CREATE TABLE \"Dbc Kunden\" (\"Nr\" INT PRIMARY KEY, name TEXT, ort TEXT, \"commit\" TEXT)")?;
    store.execute("CREATE TABLE dbc_pos (a INT, b TEXT, menge INT, PRIMARY KEY (a, b))")?;
    store.execute("CREATE TABLE dbc_nokey (x INT)")?;
    store.execute("INSERT INTO \"Dbc Kunden\" VALUES (1,'Anna','Graz','c1'), (2,'Bert','Wien',NULL), (3,'Cora','Linz',NULL)")?;
    store.execute("INSERT INTO dbc_pos VALUES (1,'it''s',5)")?;
    commit_as(store, "anna", "first")?;
    store.execute(
        "UPDATE \"Dbc Kunden\" SET ort = 'Salzburg', \"commit\" = 'c2' WHERE \"Nr\" = 1",
    )?;
    store.execute("DELETE FROM \"Dbc Kunden\" WHERE \"Nr\" = 3")?;
    commit_as(store, "bert", "second")?;

    // Somebody else works on a branch, and it is merged.
    store.query("SELECT dolt_branch('dbc_t2')")?;
    switch_branch(store, "dbc_t2")?;
    store.execute("UPDATE \"Dbc Kunden\" SET ort = 'Villach' WHERE \"Nr\" = 2")?;
    commit_as(store, "eva", "on a branch")?;
    switch_branch(store, "dbc_t1")?;
    store.execute("UPDATE dbc_pos SET menge = 6")?;
    commit_as(store, "anna", "third")?;
    store.query("SELECT dolt_merge('dbc_t2', '-m', 'merge')")?;

    let log = ask(store, json!({ "op": "log", "limit": 5 }))?;
    let messages: Vec<&str> = log["commits"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c["message"].as_str())
        .collect();
    assert_eq!(messages[0], "merge", "{log}");
    assert_eq!(messages[4], "first", "{log}");
    assert_eq!(log["has_more"], true);
    assert_eq!(
        log["commits"][0]["parents"].as_array().map(Vec::len),
        Some(2)
    );
    let only = ask(
        store,
        json!({ "op": "log", "table": "dbc_pos", "limit": 50 }),
    )?;
    assert_eq!(
        only["commits"].as_array().map(Vec::len),
        Some(2),
        "dbc_pos changed in 'first' and 'third': {only}"
    );

    // The two sides of 'second': anna's commit and bert's.
    let hash = |m: &str| -> String {
        log["commits"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|c| c["message"] == m)
            .and_then(|c| c["hash"].as_str())
            .unwrap_or("")
            .to_string()
    };
    let (first, second) = (hash("first"), hash("second"));
    let tables = ask(store, json!({ "op": "diff", "from": first, "to": second }))?;
    assert_eq!(
        tables["tables"],
        json!([{ "table": "Dbc Kunden", "change": "modified", "schema_change": false,
                 "rows_added": 0, "rows_deleted": 1, "rows_modified": 1 }])
    );
    let rows = ask(
        store,
        json!({ "op": "diff", "from": first, "to": second, "table": "Dbc Kunden" }),
    )?;
    assert_eq!(
        rows["rows"],
        json!([
            { "change": "modified", "key": { "Nr": 1 }, "cells": [
                { "column": "commit", "from": "c1", "to": "c2" },
                { "column": "ort", "from": "Graz", "to": "Salzburg" } ] },
            { "change": "removed", "key": { "Nr": 3 }, "cells": [
                { "column": "Nr", "from": 3, "to": null },
                { "column": "name", "from": "Cora", "to": null },
                { "column": "ort", "from": "Linz", "to": null } ] },
        ])
    );
    let one = ask(
        store,
        json!({ "op": "diff", "from": first, "to": second, "table": "Dbc Kunden", "limit": 1 }),
    )?;
    assert_eq!(one["has_more"], true);

    // Who set each cell, with an uncommitted change on top.
    store.execute("UPDATE \"Dbc Kunden\" SET name = 'Bertl' WHERE \"Nr\" = 2")?;
    let row = ask(
        store,
        json!({ "op": "row", "table": "Dbc Kunden", "key": { "Nr": 2 } }),
    )?;
    assert_eq!(author_of(&row, "Nr"), "anna", "{row}");
    assert_eq!(author_of(&row, "name"), "uncommitted", "{row}");
    assert_eq!(author_of(&row, "ort"), "eva", "not the merge: {row}");
    let gone = ask(
        store,
        json!({ "op": "row", "table": "Dbc Kunden", "key": { "Nr": "3" } }),
    )?;
    assert_eq!(gone["exists"], false);
    assert_eq!(gone["history"][0]["change"], "removed");
    assert_eq!(gone["history"][0]["commit"]["author"], "bert");
    let composite = ask(
        store,
        json!({ "op": "row", "table": "dbc_pos", "key": { "a": 1, "b": "it's" } }),
    )?;
    assert_eq!(author_of(&composite, "menge"), "anna", "{composite}");
    assert!(ask(
        store,
        json!({ "op": "row", "table": "dbc_nokey", "key": {} })
    )
    .is_err());

    // The table as it was.
    let old = ask(
        store,
        json!({ "op": "as_of", "table": "Dbc Kunden", "at": first }),
    )?;
    assert_eq!(old["rows"].as_array().map(Vec::len), Some(3), "{old}");
    let future = ask(
        store,
        json!({ "op": "as_of", "table": "Dbc Kunden", "at": "2999-01-01" }),
    )?;
    assert_eq!(future["rows"].as_array().map(Vec::len), Some(2));
    assert_eq!(future["columns"], json!(["Nr", "name", "ort", "commit"]));

    // A table name is not a branch: checking it out would drop the change to it.
    assert!(switch_branch(store, "Dbc Kunden").is_err());
    let now = ask(store, json!({ "op": "branches" }))?;
    assert_eq!(now["current"], "dbc_t1");
    assert_eq!(
        now["uncommitted"],
        json!([{ "table": "Dbc Kunden", "status": "modified" }])
    );

    assert!(commit(store, "  ").is_err());
    let made = commit(store, "it's \"Bertl\"")?;
    let log = ask(store, json!({ "op": "log", "limit": 1 }))?;
    assert_eq!(log["commits"][0]["hash"], json!(made));
    assert_eq!(log["commits"][0]["message"], "it's \"Bertl\"");
    assert_eq!(
        ask(store, json!({ "op": "diff" }))?["tables"],
        json!([]),
        "nothing left to commit"
    );
    assert!(commit(store, "again").is_err(), "nothing to commit");

    // The watchdog names who committed to a table that should be quiet, once.
    store.execute("CREATE TABLE system_config (k TEXT PRIMARY KEY)")?;
    store
        .query("SELECT dolt_commit('-A', '-m', 'config', '--author', 'mallory <m@example.com>')")?;
    let bus = databasecraft_core::notifications::NotificationBus::new(50);
    let alerts = bus.evaluate_watchdog(store)?;
    assert!(
        alerts.iter().any(|a| {
            a.title.contains("'system_config' Changed by mallory") && a.message.contains("config")
        }),
        "{alerts:?}"
    );
    assert_eq!(bus.evaluate_watchdog(store)?, [], "reported twice");
    Ok(())
}
