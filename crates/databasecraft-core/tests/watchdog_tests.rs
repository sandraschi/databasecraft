//! The watchdog check measures the storage of the open database and the
//! mutations of every watched table, and warns when the write-ahead log grows.

use databasecraft_core::{dispatch, Command};
use databasecraft_store::DatabaseStore;
use serde_json::Value;

type Res = Result<(), Box<dyn std::error::Error>>;

struct TempDb(std::path::PathBuf);

impl TempDb {
    fn new() -> std::io::Result<Self> {
        let dir = std::env::temp_dir().join(format!("dbcraft-watchdog-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }

    fn file(&self, name: &str) -> std::path::PathBuf {
        self.0.join(name)
    }
}

impl Drop for TempDb {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn storage_alerts(check: &Value) -> Vec<&Value> {
    check["alerts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|a| a["category"] == "disk_starvation")
        .collect()
}

#[tokio::test]
async fn a_file_database_reports_its_real_sizes() -> Res {
    let dir = TempDb::new()?;
    let store = DatabaseStore::open(dir.file("figures.dbcraft"))?;
    store.execute("CREATE TABLE t (b BLOB); INSERT INTO t VALUES (randomblob(200000));")?;

    let check = dispatch(Command::WatchdogCheck, &store).await;
    let disk = &check["disk_stats"];
    let size = |name: &str| std::fs::metadata(dir.file(name)).map(|m| m.len());
    assert_eq!(disk["db_bytes"], size("figures.dbcraft")?, "{check}");
    assert_eq!(disk["wal_bytes"], size("figures.dbcraft-wal")?);
    assert!(disk["wal_bytes"].as_u64() > Some(200_000));
    assert!(disk["free_bytes"].as_u64() > Some(0));
    Ok(())
}

#[tokio::test]
async fn a_database_without_a_wal_file_reports_zero() -> Res {
    let dir = TempDb::new()?;
    let store = DatabaseStore::open(dir.file("plain.sqlite"))?;
    store.query("PRAGMA journal_mode = DELETE")?;
    store.execute("CREATE TABLE t (id INTEGER)")?;

    let check = dispatch(Command::WatchdogCheck, &store).await;
    assert_eq!(check["disk_stats"]["wal_bytes"], 0, "{check}");
    Ok(())
}

#[tokio::test]
async fn an_in_memory_database_has_no_disk_figures() -> Res {
    let store = DatabaseStore::open_in_memory()?;
    let check = dispatch(Command::WatchdogCheck, &store).await;
    assert_eq!(check["success"], true);
    assert_eq!(check.get("disk_stats"), Some(&Value::Null));
    assert!(storage_alerts(&check).is_empty());
    Ok(())
}

#[tokio::test]
async fn an_oversized_wal_raises_an_alert_until_it_is_written_back() -> Res {
    let dir = TempDb::new()?;
    let store = DatabaseStore::open(dir.file("wal.dbcraft"))?;
    store.query("PRAGMA wal_autocheckpoint = 0")?;
    store.execute("CREATE TABLE t (b BLOB); INSERT INTO t VALUES (zeroblob(34000000));")?;

    let check = dispatch(Command::WatchdogCheck, &store).await;
    let alerts = storage_alerts(&check);
    assert_eq!(alerts.len(), 1, "{check}");
    let alert = alerts.first().ok_or("no alert")?;
    assert_eq!(alert["severity"], "warning");
    assert_eq!(alert["metrics"]["bytes"], check["disk_stats"]["wal_bytes"]);
    // It is on the bus, where the window, the CLI and MCP read it.
    let id = alert["id"].as_str().ok_or("no id")?.to_string();
    let listed = dispatch(
        Command::NotificationsList {
            severity: None,
            unacknowledged_only: None,
        },
        &store,
    )
    .await;
    assert!(listed.to_string().contains(&id));

    // The suggested action works as written.
    let action = alert["suggested_action"].as_str().unwrap_or("");
    let sql = action
        .split('`')
        .nth(1)
        .ok_or("no statement in the action")?;
    let sql = sql.to_string();
    let done = dispatch(Command::Query { sql }, &store).await;
    assert_eq!(done["success"], true, "{done}");
    let check = dispatch(Command::WatchdogCheck, &store).await;
    assert_eq!(check["disk_stats"]["wal_bytes"], 0);
    assert!(storage_alerts(&check).is_empty());
    Ok(())
}

#[tokio::test]
async fn every_watched_table_reports_its_mutations_and_limit() -> Res {
    let store = DatabaseStore::open_in_memory()?;
    for _ in 0..2 {
        let table = "roles".to_string();
        dispatch(Command::WatchdogRecordMutation { table }, &store).await;
    }
    let check = dispatch(Command::WatchdogCheck, &store).await;
    let rules = dispatch(Command::WatchdogRules, &store).await;
    let rules = rules["config"]["quiescent_tables"]
        .as_array()
        .ok_or("no rules")?
        .clone();
    let stats = check["quiescent_stats"].as_object().ok_or("no figures")?;
    assert_eq!(stats.len(), rules.len());
    for rule in rules {
        let row = &stats[rule["table"].as_str().unwrap_or("")];
        assert_eq!(row["max_per_minute"], rule["max_mutations_per_minute"]);
    }
    assert_eq!(stats["roles"]["mutations_last_minute"], 2);
    assert_eq!(stats["system_config"]["mutations_last_minute"], 0);
    Ok(())
}
