//! Batch insert and transactions: all or nothing, values bound, and the database
//! still usable after a rollback (no transaction left open).

use databasecraft_core::{dispatch, tools::call_tool, Command, TxStatement, MAX_BATCH};
use databasecraft_store::DatabaseStore;
use serde_json::{json, Value};

type TestResult = Result<(), Box<dyn std::error::Error>>;

async fn setup(store: &DatabaseStore) -> TestResult {
    store.execute(
        "CREATE TABLE people (id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE, city TEXT);
         CREATE TABLE accounts (id INTEGER PRIMARY KEY, owner TEXT, balance INTEGER CHECK (balance >= 0));
         INSERT INTO accounts VALUES (1, 'Anna', 100), (2, 'Jörg', 50);",
    )?;
    Ok(())
}

async fn rows(store: &DatabaseStore, sql: &str) -> Value {
    dispatch(
        Command::Query {
            sql: sql.to_string(),
        },
        store,
    )
    .await["rows"]
        .clone()
}

fn stmt(sql: &str, params: Value) -> TxStatement {
    TxStatement {
        sql: sql.to_string(),
        params: params.as_array().cloned().unwrap_or_default(),
    }
}

#[tokio::test]
async fn batch_insert_all_records() -> TestResult {
    let store = DatabaseStore::open_in_memory()?;
    setup(&store).await?;
    let hostile = "O'Brien'); DROP TABLE people; --";
    let res = dispatch(
        Command::BatchInsert {
            table: "people".into(),
            records: vec![
                json!({"name": "Anna", "city": "Wien"}),
                json!({"name": hostile}),
                json!({"name": "Müller, Jörg", "city": null}),
            ],
        },
        &store,
    )
    .await;
    assert_eq!(res["success"], true, "{res}");
    assert_eq!(res["inserted"], 3);
    assert_eq!(
        rows(&store, "SELECT name, city FROM people ORDER BY id").await,
        json!([["Anna", "Wien"], [hostile, null], ["Müller, Jörg", null]])
    );
    Ok(())
}

#[tokio::test]
async fn batch_insert_failure_keeps_nothing() -> TestResult {
    let store = DatabaseStore::open_in_memory()?;
    setup(&store).await?;
    let res = dispatch(
        Command::BatchInsert {
            table: "people".into(),
            records: vec![
                json!({"name": "Anna"}),
                json!({"name": "Ben"}),
                json!({"name": "Anna"}), // UNIQUE violation
                json!({"name": "Cleo"}),
            ],
        },
        &store,
    )
    .await;
    assert_eq!(res["success"], false, "{res}");
    assert_eq!(res["failed_record"], 2);
    assert_eq!(res["inserted"], 0);
    assert_eq!(
        rows(&store, "SELECT COUNT(*) FROM people").await,
        json!([[0]])
    );

    // Not left inside a transaction: the next batch commits normally.
    let ok = dispatch(
        Command::BatchInsert {
            table: "people".into(),
            records: vec![json!({"name": "Dora"})],
        },
        &store,
    )
    .await;
    assert_eq!(ok["success"], true, "{ok}");
    assert_eq!(
        rows(&store, "SELECT name FROM people").await,
        json!([["Dora"]])
    );
    Ok(())
}

#[tokio::test]
async fn transaction_commits_with_bound_params() -> TestResult {
    let store = DatabaseStore::open_in_memory()?;
    setup(&store).await?;
    let res = dispatch(
        Command::Transaction {
            statements: vec![
                stmt(
                    "UPDATE accounts SET balance = balance - ?1 WHERE id = ?2",
                    json!([30, 1]),
                ),
                stmt(
                    "UPDATE accounts SET balance = balance + ?1 WHERE id = ?2",
                    json!([30, 2]),
                ),
                stmt(
                    "INSERT INTO people (name) VALUES (?1)",
                    json!(["x'); DELETE FROM accounts; --"]),
                ),
            ],
        },
        &store,
    )
    .await;
    assert_eq!(res["success"], true, "{res}");
    assert_eq!(res["rows_affected"], json!([1, 1, 1]));
    assert_eq!(res["total_rows_affected"], 3);
    assert_eq!(
        rows(&store, "SELECT balance FROM accounts ORDER BY id").await,
        json!([[70], [80]])
    );
    Ok(())
}

#[tokio::test]
async fn transaction_failure_rolls_back_everything() -> TestResult {
    let store = DatabaseStore::open_in_memory()?;
    setup(&store).await?;
    // Second statement breaks CHECK (balance >= 0): the first must be undone too.
    let res = dispatch(
        Command::Transaction {
            statements: vec![
                stmt(
                    "UPDATE accounts SET balance = balance + 500 WHERE id = 2",
                    json!([]),
                ),
                stmt(
                    "UPDATE accounts SET balance = balance - 500 WHERE id = 1",
                    json!([]),
                ),
            ],
        },
        &store,
    )
    .await;
    assert_eq!(res["success"], false, "{res}");
    assert_eq!(res["failed_statement"], 1);
    assert_eq!(res["rolled_back"], true);
    assert_eq!(
        rows(&store, "SELECT balance FROM accounts ORDER BY id").await,
        json!([[100], [50]])
    );

    // A bad statement (syntax) is reported the same way, and the store stays usable.
    let bad = dispatch(
        Command::Transaction {
            statements: vec![
                stmt("DELETE FROM accounts", json!([])),
                stmt("DELET FROM people", json!([])),
            ],
        },
        &store,
    )
    .await;
    assert_eq!(bad["failed_statement"], 1, "{bad}");
    assert_eq!(
        rows(&store, "SELECT COUNT(*) FROM accounts").await,
        json!([[2]])
    );
    let ok = dispatch(
        Command::Transaction {
            statements: vec![stmt("DELETE FROM accounts WHERE id = ?1", json!([2]))],
        },
        &store,
    )
    .await;
    assert_eq!(ok["success"], true, "{ok}");
    Ok(())
}

#[tokio::test]
async fn limits_and_bad_input_are_refused() -> TestResult {
    let store = DatabaseStore::open_in_memory()?;
    setup(&store).await?;
    let empty = dispatch(Command::Transaction { statements: vec![] }, &store).await;
    assert_eq!(empty["success"], false);
    let too_many = dispatch(
        Command::BatchInsert {
            table: "people".into(),
            records: vec![json!({"name": "a"}); MAX_BATCH + 1],
        },
        &store,
    )
    .await;
    assert!(
        too_many["error"].as_str().unwrap_or("").contains("at most"),
        "{too_many}"
    );
    let not_obj = dispatch(
        Command::BatchInsert {
            table: "people".into(),
            records: vec![json!({"name": "a"}), json!(["b"])],
        },
        &store,
    )
    .await;
    assert!(
        not_obj["error"].as_str().unwrap_or("").contains("record 1"),
        "{not_obj}"
    );
    let bad_table = dispatch(
        Command::BatchInsert {
            table: "people; DROP TABLE accounts".into(),
            records: vec![json!({"name": "a"})],
        },
        &store,
    )
    .await;
    assert_eq!(bad_table["success"], false);
    Ok(())
}

#[test]
fn mcp_tools_check_argument_shapes() -> TestResult {
    let rt = tokio::runtime::Runtime::new()?;
    let store = DatabaseStore::open_in_memory()?;
    rt.block_on(setup(&store))?;
    let shape = call_tool(
        &rt,
        &store,
        "db_transaction",
        &json!({"statements": "DROP TABLE people"}),
    );
    assert_eq!(shape["success"], false, "{shape}");
    let not_array = call_tool(
        &rt,
        &store,
        "db_batch_insert",
        &json!({"table": "people", "records": {"name": "x"}}),
    );
    assert_eq!(not_array["success"], false, "{not_array}");
    let ok = call_tool(
        &rt,
        &store,
        "db_batch_insert",
        &json!({"table": "people", "records": [{"name": "Eve"}, {"name": "Finn"}]}),
    );
    assert_eq!(ok["inserted"], 2, "{ok}");
    let tx = call_tool(
        &rt,
        &store,
        "db_transaction",
        &json!({"statements": [{"sql": "DELETE FROM people WHERE name = ?1", "params": ["Eve"]}, {"sql": "DELETE FROM accounts"}]}),
    );
    assert_eq!(tx["rows_affected"], json!([1, 2]), "{tx}");
    assert_eq!(
        rt.block_on(rows(&store, "SELECT name FROM people")),
        json!([["Finn"]])
    );
    Ok(())
}
