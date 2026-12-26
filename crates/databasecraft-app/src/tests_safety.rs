//! The window must not change data the user did not mean to change, and the live control
//! channel must not run anything for a stranger.

use super::*;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const TOKEN: &str = "0123456789abcdef-test";

/// Serve a scratch database, send `lines`, and return the store and everything answered.
fn talk(lines: &[&str]) -> Result<(Arc<DatabaseStore>, String), Box<dyn std::error::Error>> {
    let rt = Runtime::new()?;
    let store = Arc::new(DatabaseStore::open_in_memory()?);
    store.execute("CREATE TABLE shots (id INTEGER);")?;
    let shared: gui::SharedStore = Arc::new(std::sync::RwLock::new(store.clone()));
    let listener = rt.block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))?;
    let addr = listener.local_addr()?;
    rt.spawn(control::serve(listener, shared, TOKEN.to_string()));

    let mut socket = std::net::TcpStream::connect(addr)?;
    socket.set_read_timeout(Some(std::time::Duration::from_secs(5)))?;
    for line in lines {
        // The server may hang up in the middle, which is what a stranger should see.
        let _ = writeln!(socket, "{line}");
    }
    let _ = socket.shutdown(std::net::Shutdown::Write);
    let mut answers = String::new();
    let mut reader = BufReader::new(socket);
    while reader.read_line(&mut answers).unwrap_or(0) > 0 {}
    Ok((store, answers))
}

fn has_shots(store: &DatabaseStore) -> bool {
    store
        .list_tables()
        .is_ok_and(|t| t.contains(&"shots".to_string()))
}

const DROP: &str = r#"{"method":"tools/call","id":1,"params":{"name":"db_query","arguments":{"sql":"DROP TABLE shots"}}}"#;

#[test]
fn a_web_page_cannot_run_sql_through_the_control_port() -> TestResult {
    let (store, _) = talk(&[
        "POST / HTTP/1.1",
        "Host: 127.0.0.1",
        "Content-Type: text/plain",
        "",
        DROP,
    ])?;
    assert!(has_shots(&store));
    Ok(())
}

#[test]
fn the_control_port_needs_the_right_token_first() -> TestResult {
    let wrong = r#"{"method":"auth","token":"0123456789abcdef-tesT"}"#;
    let empty = r#"{"method":"auth","token":""}"#;
    for first in [DROP, wrong, empty, r#"{"method":"auth"}"#] {
        let (store, answers) = talk(&[first, DROP])?;
        assert!(has_shots(&store), "{first}: {answers}");
    }
    Ok(())
}

#[test]
fn the_control_port_works_with_the_token() -> TestResult {
    let hello = json!({ "method": "auth", "token": TOKEN }).to_string();
    let (store, answers) = talk(&[&hello, DROP])?;
    assert!(!has_shots(&store), "{answers}");
    assert_eq!(answers.lines().count(), 2, "{answers}");
    Ok(())
}

#[test]
fn the_control_port_is_closed_unless_asked_for() -> TestResult {
    let (_, control, _) = split_args(Vec::new())?;
    assert_eq!(json!(control), Value::Null);
    let (_, control, _) = split_args(vec!["--control".into(), "49613".into()])?;
    assert_eq!(json!(control), json!(49613));
    Ok(())
}

fn window(sql: &str, table: &str) -> Result<gui::DatabaseCraftGui, Box<dyn std::error::Error>> {
    let store = Arc::new(DatabaseStore::open_in_memory()?);
    store.execute(sql)?;
    let mut gui = gui::DatabaseCraftGui::new(store, Arc::new(Runtime::new()?));
    gui.init_canvas_for_table(table);
    Ok(gui)
}

fn edit(gui: &mut gui::DatabaseCraftGui, col: &str, shown: &str, typed: &str) {
    gui.start_cell_edit(
        "t".to_string(),
        "id".to_string(),
        json!(1),
        col.to_string(),
        shown.to_string(),
    );
    if let Some(e) = gui.active_cell_edit.as_mut() {
        e.edit_str = typed.to_string();
    }
    gui.commit_cell_edit();
}

fn stored(gui: &gui::DatabaseCraftGui, col: &str) -> Result<Value, Box<dyn std::error::Error>> {
    let sql = format!("SELECT typeof({col}), {col} FROM t WHERE id = 1");
    Ok(json!(gui.store.query(&sql)?.rows[0]))
}

const TABLE: &str =
    "CREATE TABLE t (id INTEGER PRIMARY KEY, txt TEXT, num INTEGER, ratio REAL, loose);
     INSERT INTO t VALUES (1, 'x', 1, 1.5, 'x');";

#[test]
fn typed_text_is_stored_as_typed() -> TestResult {
    let mut gui = window(TABLE, "t")?;
    for typed in ["007", "+436641234567", "1e5", "null", "true", "1.50", "42"] {
        edit(&mut gui, "txt", "x", typed);
        assert_eq!(stored(&gui, "txt")?, json!(["text", typed]));
    }
    for typed in ["007", "+43", "1e5"] {
        edit(&mut gui, "loose", "x", typed);
        assert_eq!(stored(&gui, "loose")?, json!(["text", typed]));
    }
    edit(&mut gui, "loose", "x", "42");
    assert_eq!(stored(&gui, "loose")?, json!(["integer", 42]));
    edit(&mut gui, "num", "1", "42");
    assert_eq!(stored(&gui, "num")?, json!(["integer", 42]));
    edit(&mut gui, "ratio", "1.5", "2.5");
    assert_eq!(stored(&gui, "ratio")?, json!(["real", 2.5]));
    edit(&mut gui, "num", "42", "null");
    assert_eq!(stored(&gui, "num")?, json!(["null", null]));
    edit(&mut gui, "txt", "42", "NULL");
    assert_eq!(stored(&gui, "txt")?, json!(["null", null]));
    Ok(())
}

#[test]
fn leaving_a_cell_unchanged_changes_nothing() -> TestResult {
    let mut gui = window(
        "CREATE TABLE t (id INTEGER PRIMARY KEY, txt TEXT, pic BLOB, none TEXT);
         INSERT INTO t VALUES (1, '1e5', x'00ff', NULL);",
        "t",
    )?;
    edit(&mut gui, "txt", "1e5", "1e5");
    edit(&mut gui, "pic", "0x00ff", "0x00ff");
    edit(&mut gui, "none", "", "");
    assert_eq!(stored(&gui, "txt")?, json!(["text", "1e5"]));
    assert_eq!(stored(&gui, "pic")?, json!(["blob", "0x00ff"]));
    assert_eq!(stored(&gui, "none")?, json!(["null", null]));
    assert!(gui.cell_undo_stack.is_empty());
    Ok(())
}

#[test]
fn undo_restores_the_exact_old_value() -> TestResult {
    let mut gui = window(
        "CREATE TABLE t (id INTEGER PRIMARY KEY, none TEXT, code TEXT);
         INSERT INTO t VALUES (1, NULL, '007');",
        "t",
    )?;
    edit(&mut gui, "none", "", "abc");
    gui.undo_cell_mutation();
    assert_eq!(stored(&gui, "none")?, json!(["null", null]));
    edit(&mut gui, "code", "007", "8");
    gui.undo_cell_mutation();
    assert_eq!(stored(&gui, "code")?, json!(["text", "007"]));
    Ok(())
}

#[test]
fn a_row_without_its_key_cannot_be_edited() -> TestResult {
    // The key column is hidden or missing: the row number is not a key.
    let record = json!({ "txt": "x" });
    let obj = record.as_object().ok_or("object")?;
    let key = gui::row_key(obj, "id");
    assert_eq!(key, Value::Null);
    let mut gui = window(TABLE, "t")?;
    gui.start_cell_edit("t".into(), "id".into(), key, "txt".into(), "x".into());
    assert!(gui.active_cell_edit.is_none());
    Ok(())
}

#[test]
fn a_changed_key_can_be_undone_and_redone() -> TestResult {
    let mut gui = window(TABLE, "t")?;
    let ids = |gui: &gui::DatabaseCraftGui| gui.store.query("SELECT id FROM t ORDER BY id");
    let before = ids(&gui)?.rows;
    let key = before[0][0].clone();
    gui.start_cell_edit(
        "t".into(),
        "id".into(),
        key.clone(),
        "id".into(),
        key.to_string(),
    );
    if let Some(edit) = gui.active_cell_edit.as_mut() {
        edit.edit_str = "77".to_string();
    }
    gui.commit_cell_edit();
    let changed = ids(&gui)?.rows;
    assert!(changed.iter().any(|r| r[0] == json!(77)), "{changed:?}");
    gui.undo_cell_mutation();
    assert_eq!(ids(&gui)?.rows, before);
    gui.redo_cell_mutation();
    assert_eq!(ids(&gui)?.rows, changed);
    Ok(())
}

#[test]
fn an_undo_that_cannot_work_says_so_and_does_not_block_earlier_ones() -> TestResult {
    let mut gui = window(
        "CREATE TABLE t (id INTEGER PRIMARY KEY, txt TEXT);
         INSERT INTO t VALUES (1, 'one'), (2, 'two');",
        "t",
    )?;
    for (id, old) in [(1, "one"), (2, "two")] {
        gui.start_cell_edit("t".into(), "id".into(), json!(id), "txt".into(), old.into());
        if let Some(edit) = gui.active_cell_edit.as_mut() {
            edit.edit_str = "new".to_string();
        }
        gui.commit_cell_edit();
    }
    gui.store.execute("DELETE FROM t WHERE id = 2")?;
    gui.undo_cell_mutation();
    assert!(
        gui.status_message.contains("failed"),
        "{}",
        gui.status_message
    );
    gui.undo_cell_mutation();
    assert_eq!(
        json!(gui.store.query("SELECT txt FROM t")?.rows),
        json!([["one"]])
    );
    Ok(())
}
