//! Write-path safety tests (2026-12-09): values must travel as bound parameters,
//! failures must be reported, and salvage must copy data losslessly.

use databasecraft_core::{dispatch, Command};
use databasecraft_store::DatabaseStore;
use serde_json::json;
use std::path::PathBuf;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn temp_path(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!(
        "dbcraft-test-{}-{nanos}-{name}",
        std::process::id()
    ))
}

async fn setup_people(store: &DatabaseStore) -> TestResult {
    let res = dispatch(
        Command::Execute {
            sql: "CREATE TABLE people (id INTEGER PRIMARY KEY, name TEXT, note TEXT, active INTEGER, score REAL, meta TEXT);"
                .to_string(),
        },
        store,
    )
    .await;
    assert_eq!(res["success"], true, "create table failed: {res}");
    Ok(())
}

#[tokio::test]
async fn insert_hostile_values_roundtrip_exactly() -> TestResult {
    let store = DatabaseStore::open_in_memory()?;
    setup_people(&store).await?;

    let hostile = "O'Brien'); DROP TABLE people; --";
    let unicode = "\u{65E5}\u{672C}\u{8A9E} \u{00FC}\u{00F1}\u{00EF} \u{1F600}";
    let res = dispatch(
        Command::RecordInsert {
            table: "people".to_string(),
            record: json!({
                "name": hostile,
                "note": unicode,
                "active": true,
                "score": 1.25,
                "meta": {"tags": ["a", "b'c"]},
            }),
        },
        &store,
    )
    .await;
    assert_eq!(res["success"], true, "insert failed: {res}");
    let id = res["inserted_id"]
        .as_i64()
        .ok_or("inserted_id not an integer")?;
    assert_eq!(id, 1);

    let q = dispatch(
        Command::Query {
            sql: "SELECT name, note, active, score, meta FROM people WHERE id = 1;".to_string(),
        },
        &store,
    )
    .await;
    assert_eq!(
        q["row_count"], 1,
        "table must still exist with one row: {q}"
    );
    let row = &q["rows"][0];
    assert_eq!(row[0], json!(hostile));
    assert_eq!(row[1], json!(unicode));
    assert_eq!(row[2], json!(1));
    assert_eq!(row[3], json!(1.25));
    let meta: serde_json::Value =
        serde_json::from_str(row[4].as_str().ok_or("meta not stored as text")?)?;
    assert_eq!(meta, json!({"tags": ["a", "b'c"]}));
    Ok(())
}

#[tokio::test]
async fn insert_null_and_default_values() -> TestResult {
    let store = DatabaseStore::open_in_memory()?;
    setup_people(&store).await?;

    let res = dispatch(
        Command::RecordInsert {
            table: "people".to_string(),
            record: json!({"name": null}),
        },
        &store,
    )
    .await;
    assert_eq!(res["success"], true, "{res}");

    // An empty record used to produce invalid SQL "INSERT INTO t () VALUES ()".
    let res = dispatch(
        Command::RecordInsert {
            table: "people".to_string(),
            record: json!({}),
        },
        &store,
    )
    .await;
    assert_eq!(
        res["success"], true,
        "empty record should insert defaults: {res}"
    );
    assert_eq!(res["inserted_id"], json!(2));

    let q = dispatch(
        Command::Query {
            sql: "SELECT COUNT(*) FROM people WHERE name IS NULL;".to_string(),
        },
        &store,
    )
    .await;
    assert_eq!(q["rows"][0][0], json!(2));
    Ok(())
}

#[tokio::test]
async fn update_and_delete_use_parameters() -> TestResult {
    let store = DatabaseStore::open_in_memory()?;
    setup_people(&store).await?;
    for name in ["a", "b"] {
        dispatch(
            Command::RecordInsert {
                table: "people".to_string(),
                record: json!({"name": name}),
            },
            &store,
        )
        .await;
    }

    let res = dispatch(
        Command::RecordUpdate {
            table: "people".to_string(),
            id: 1,
            changes: json!({"name": "x' WHERE 1=1; --", "score": null}),
        },
        &store,
    )
    .await;
    assert_eq!(res["rows_affected"], 1, "{res}");

    let q = dispatch(
        Command::Query {
            sql: "SELECT name FROM people ORDER BY id;".to_string(),
        },
        &store,
    )
    .await;
    assert_eq!(q["rows"][0][0], json!("x' WHERE 1=1; --"));
    assert_eq!(q["rows"][1][0], json!("b"), "row 2 must be untouched");

    let res = dispatch(
        Command::RecordUpdate {
            table: "people".to_string(),
            id: 1,
            changes: json!({}),
        },
        &store,
    )
    .await;
    assert_eq!(
        res["success"], false,
        "empty changes must be rejected: {res}"
    );

    let res = dispatch(
        Command::RecordDelete {
            table: "people".to_string(),
            id: 2,
        },
        &store,
    )
    .await;
    assert_eq!(res["rows_affected"], 1, "{res}");
    Ok(())
}

#[tokio::test]
async fn synthetic_insert_reports_failures() -> TestResult {
    let store = DatabaseStore::open_in_memory()?;
    // Every insert violates the CHECK constraint.
    store.execute("CREATE TABLE blocked (id INTEGER PRIMARY KEY, label TEXT CHECK (0));")?;

    let res = dispatch(
        Command::AiGenerateSynthetic {
            table: "blocked".to_string(),
            count: 3,
            insert: Some(true),
        },
        &store,
    )
    .await;
    assert_eq!(res["inserted"], false, "must not claim insertion: {res}");
    assert_eq!(res["success"], false, "{res}");
    assert_eq!(res["inserted_rows"], 0);
    assert_eq!(res["insert_errors"].as_array().map(|a| a.len()), Some(3));
    Ok(())
}

#[test]
fn salvage_preserves_blobs_and_reals() -> TestResult {
    let src_path = temp_path("src.db");
    let dst_path = temp_path("dst.db");
    {
        let src = DatabaseStore::open(&src_path)?;
        src.execute(
            "CREATE TABLE files (id INTEGER PRIMARY KEY, data BLOB, ratio REAL, label TEXT);",
        )?;
        src.execute_raw_params(
            "INSERT INTO files (data, ratio, label) VALUES (?1, ?2, ?3);",
            &[
                rusqlite::types::Value::Blob(vec![0x00, 0xff, 0x10, 0x27]),
                rusqlite::types::Value::Real(0.1),
                rusqlite::types::Value::Text("it's".to_string()),
            ],
        )?;
        let report = src.salvage_to(dst_path.to_string_lossy().as_ref())?;
        assert!(
            report.action_taken.contains("recovered 1 rows"),
            "{}",
            report.action_taken
        );
    }
    let dst = DatabaseStore::open(&dst_path)?;
    let q = dst.query("SELECT typeof(data), hex(data), ratio, label FROM files;")?;
    assert_eq!(q.rows[0][0], json!("blob"), "BLOB must stay a BLOB");
    assert_eq!(q.rows[0][1], json!("00FF1027"));
    assert_eq!(q.rows[0][2], json!(0.1));
    assert_eq!(q.rows[0][3], json!("it's"));
    drop(dst);
    for p in [&src_path, &dst_path] {
        let _ = std::fs::remove_file(p);
        let _ = std::fs::remove_file(format!("{}-wal", p.display()));
        let _ = std::fs::remove_file(format!("{}-shm", p.display()));
    }
    Ok(())
}

#[test]
fn backup_into_path_with_apostrophe() -> TestResult {
    let store = DatabaseStore::open_in_memory()?;
    store.execute("CREATE TABLE t (x INTEGER); INSERT INTO t VALUES (42);")?;
    let target = temp_path("o'neil backup.db");
    store.backup_into(target.to_string_lossy().as_ref())?;
    let copy = DatabaseStore::open(&target)?;
    let q = copy.query("SELECT x FROM t;")?;
    assert_eq!(q.rows[0][0], json!(42));
    drop(copy);
    let _ = std::fs::remove_file(&target);
    Ok(())
}
