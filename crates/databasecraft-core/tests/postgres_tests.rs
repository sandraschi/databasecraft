//! PostgreSQL / Doltgres backend tests.
//!
//! The dialect translation tests always run. The server tests need a real server and
//! are `#[ignore]`d; run them with
//!   DATABASECRAFT_TEST_PG_URL=postgres://user:pass@127.0.0.1:PORT/db \
//!   DATABASECRAFT_TEST_DOLTGRES_URL=postgres://user:pass@127.0.0.1:PORT/db \
//!   DATABASECRAFT_TEST_PG_TLS_URL=postgres://user:pass@localhost:PORT/db \
//!   DATABASECRAFT_TEST_PG_CA=/path/to/ca.crt \
//!   cargo test -p databasecraft-core --test postgres_tests -- --ignored --test-threads=1
//! A missing URL makes the test fail loudly rather than pass silently.

use databasecraft_core::canvas::{
    sqlite_to_postgres, CanvasColumn, CanvasCompiler, CanvasFilter, CanvasNestedRelation,
    CanvasSpec, FilterOp,
};
use databasecraft_core::{dispatch, Command};
use databasecraft_store::{DatabaseStore, SqlDialect};
use serde_json::json;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn dialect_rewrites_compiler_constructs_only() {
    let sql = "SELECT (SELECT COALESCE(json_group_array(json_object('n', c.\"name\", 'kids', json((SELECT 1)))), json('[]')) FROM t AS c WHERE c.\"name\" LIKE '%json_group_array(json_object( LIKE x%') AS k";
    let pg = sqlite_to_postgres(sql);
    assert!(pg.contains("COALESCE(json_agg(json_build_object('n'"));
    assert!(pg.contains("'[]'::json"));
    assert!(pg.contains("'kids', ((SELECT 1))"));
    assert!(pg.contains("c.\"name\" ILIKE '"));
    // The literal is untouched.
    assert!(pg.contains("'%json_group_array(json_object( LIKE x%'"));
}

fn url(var: &str) -> Result<String, Box<dyn std::error::Error>> {
    std::env::var(var)
        .map_err(|_| format!("{var} is not set; see the header of postgres_tests.rs").into())
}

/// Shop schema with a 1:N relation, mixed types and a sequence-backed id.
fn setup_shop(store: &DatabaseStore) -> TestResult {
    store.execute(
        "DROP TABLE IF EXISTS order_items; DROP TABLE IF EXISTS orders; DROP TABLE IF EXISTS customers;
         CREATE TABLE customers (id SERIAL PRIMARY KEY, name VARCHAR(80) NOT NULL, city TEXT, vip BOOLEAN DEFAULT false, joined DATE);
         CREATE TABLE orders (id SERIAL PRIMARY KEY, customer_id INTEGER NOT NULL REFERENCES customers(id), total NUMERIC(10,2), note TEXT);
         INSERT INTO customers (name, city, vip, joined) VALUES ('Ada', 'Wien', true, '2024-01-02'), ('Bob', 'Graz', false, NULL);
         INSERT INTO orders (customer_id, total, note) VALUES (1, 10.50, 'first'), (1, 20.00, NULL), (2, 5.25, 'it''s small');",
    )?;
    Ok(())
}

async fn exercise_backend(store: &DatabaseStore) -> TestResult {
    setup_shop(store)?;

    // Introspection
    let tables = store.list_tables()?;
    assert!(
        tables.contains(&"customers".to_string()) && tables.contains(&"orders".to_string()),
        "{tables:?}"
    );
    let orders = store.table_schema("orders")?;
    assert!(
        orders.columns.iter().any(|c| c.name == "id" && c.pk),
        "{orders:?}"
    );
    assert!(
        orders
            .foreign_keys
            .iter()
            .any(|fk| fk.from == "customer_id" && fk.table == "customers" && fk.to == "id"),
        "foreign key missing: {:?}",
        orders.foreign_keys
    );

    // Typed results over the text protocol
    let q = store.query("SELECT id, name, vip, joined, (SELECT SUM(total) FROM orders o WHERE o.customer_id = c.id) AS spent FROM customers c ORDER BY id;")?;
    assert_eq!(q.row_count, 2);
    assert_eq!(q.rows[0][0], json!(1));
    assert_eq!(q.rows[0][2], json!(true));
    assert_eq!(q.rows[0][3], json!("2024-01-02"));
    assert_eq!(q.rows[0][4], json!(30.5));

    // Writes through the command bus: bound text parameters cast to real types
    let ins = dispatch(
        Command::RecordInsert {
            table: "customers".to_string(),
            record: json!({"name": "O'Neil; DROP TABLE customers; --", "city": null, "vip": true, "joined": "2026-12-09"}),
        },
        store,
    )
    .await;
    assert_eq!(ins["success"], true, "{ins}");
    assert_eq!(
        ins["inserted_id"],
        json!(3),
        "lastval() should report the serial id: {ins}"
    );
    let upd = dispatch(
        Command::RecordUpdate {
            table: "orders".to_string(),
            id: 3,
            changes: json!({"total": 7.75, "note": "updated"}),
        },
        store,
    )
    .await;
    assert_eq!(upd["rows_affected"], 1, "{upd}");
    let check = store.query("SELECT total, note FROM orders WHERE id = 3;")?;
    assert_eq!(check.rows[0], vec![json!(7.75), json!("updated")]);
    store.update_cell("customers", "id", &json!(2), "city", &json!("Linz"))?;
    let city = store.query("SELECT city FROM customers WHERE id = 2;")?;
    assert_eq!(city.rows[0][0], json!("Linz"));
    // One cell means one row here too, and the old value comes back for undo.
    let old = store.replace_cell("orders", "id", &json!(3), "total", &json!("8.25"))?;
    assert_eq!(old, json!(7.75));
    store.replace_cell("orders", "id", &json!(3), "total", &old)?;
    let two = store.replace_cell("orders", "customer_id", &json!(1), "note", &json!("x"));
    assert!(two.is_err(), "{two:?}");
    let none = store.replace_cell("orders", "id", &json!(99), "note", &json!("x"));
    assert!(none.is_err(), "{none:?}");
    assert_eq!(
        store
            .query("SELECT COUNT(*) FROM orders WHERE note = 'x'")?
            .rows[0][0],
        json!(0)
    );
    assert_eq!(
        store.query("SELECT COUNT(*) FROM customers;")?.rows[0][0],
        json!(3)
    );

    // Statement check: compiles without running, read-only detection, multi-statement rejected
    assert!(store.check_statement("SELECT * FROM orders")?);
    assert!(!store.check_statement("DELETE FROM orders WHERE id = 1")?);
    assert!(store
        .check_statement("SELECT 1; DROP TABLE orders")
        .is_err());
    assert!(store.check_statement("SELECT nope FROM orders").is_err());
    assert_eq!(
        store.query("SELECT COUNT(*) FROM orders;")?.rows[0][0],
        json!(3)
    );

    // Relational canvas: nested 1:N without row explosion, case-insensitive filter
    let mut spec = CanvasSpec::new("customers");
    spec.columns = vec![CanvasColumn::new("name")];
    spec.filters = vec![CanvasFilter {
        column: "city".to_string(),
        op: FilterOp::Like,
        value: json!("%wien%"),
    }];
    let relation: CanvasNestedRelation = serde_json::from_value(json!({
        "relation_name": "orders",
        "target_table": "orders",
        "parent_key_col": "id",
        "foreign_key_col": "customer_id",
        "columns": [CanvasColumn::new("total")],
    }))?;
    spec.nested_relations = vec![relation];
    let canvas = CanvasCompiler::execute(store, &spec)?;
    let rows = canvas["data"].as_array().ok_or("no data rows")?;
    assert_eq!(rows.len(), 1, "ILIKE should match 'Wien': {canvas}");
    assert_eq!(
        rows[0]["orders"].as_array().map(|a| a.len()),
        Some(2),
        "{canvas}"
    );

    // VACUUM is real maintenance on Postgres too, so it is allowed.
    let vac = dispatch(Command::Vacuum, store).await;
    assert_eq!(vac["success"], true, "{vac}");
    // SQLite-only features (vector store, FTS5, salvage) fail clearly instead of oddly.
    let vec_init = dispatch(
        Command::VectorInit {
            table: "embeddings".to_string(),
            dimensions: 8,
        },
        store,
    )
    .await;
    assert_eq!(vec_init["success"], false, "{vec_init}");
    assert!(
        vec_init["error"]
            .as_str()
            .unwrap_or("")
            .contains("only available for SQLite"),
        "{vec_init}"
    );
    assert!(store.list_perspectives()?.is_empty());
    Ok(())
}

#[tokio::test]
#[ignore]
async fn postgres_backend_end_to_end() -> TestResult {
    let store = DatabaseStore::connect_postgres(&url("DATABASECRAFT_TEST_PG_URL")?)?;
    assert_eq!(store.dialect(), SqlDialect::Postgres);
    let status = dispatch(Command::Status, &store).await;
    assert_eq!(status["engine"]["engine"], "postgres", "{status}");
    let label = status["engine"]["connection"].as_str().unwrap_or("");
    let password = url("DATABASECRAFT_TEST_PG_URL")?
        .split('@')
        .next()
        .and_then(|userinfo| userinfo.rsplit(':').next())
        .unwrap_or("")
        .to_string();
    // User and password may be equal (admin/admin), so look for the userinfo form.
    assert!(
        !password.is_empty() && !label.contains(&format!(":{password}@")),
        "label leaks password: {label}"
    );
    exercise_backend(&store).await
}

#[tokio::test]
#[ignore]
async fn doltgres_backend_end_to_end() -> TestResult {
    let store = DatabaseStore::connect_postgres(&url("DATABASECRAFT_TEST_DOLTGRES_URL")?)?;
    let status = dispatch(Command::Status, &store).await;
    assert_eq!(
        status["engine"]["engine"], "doltgres",
        "Dolt detection failed: {status}"
    );
    assert!(status["engine"]["dolt_version"].is_string(), "{status}");
    exercise_backend(&store).await
}

#[test]
fn connection_label_hides_password() -> TestResult {
    // Connect to a port nothing listens on: we only need the error path, and the
    // error must not echo the password either.
    match DatabaseStore::connect_postgres("postgres://admin:topsecret@127.0.0.1:9/none") {
        Ok(_) => Err("connect to a closed port must fail".into()),
        Err(e) => {
            assert!(!e.to_string().contains("topsecret"), "{e}");
            Ok(())
        }
    }
}

/// Transactions and batch insert on a real server: all or nothing, including after a
/// failure the next transaction still commits (no BEGIN left open on the worker).
#[tokio::test]
#[ignore]
async fn postgres_transaction_and_batch_insert() -> TestResult {
    use databasecraft_core::TxStatement;
    let store = DatabaseStore::connect_postgres(&url("DATABASECRAFT_TEST_PG_URL")?)?;
    store.execute(
        "DROP TABLE IF EXISTS dbc_tx_accounts;
         CREATE TABLE dbc_tx_accounts (id SERIAL PRIMARY KEY, owner TEXT NOT NULL UNIQUE, balance INTEGER CHECK (balance >= 0));",
    )?;
    let batch = dispatch(
        Command::BatchInsert {
            table: "dbc_tx_accounts".into(),
            records: vec![
                json!({"owner": "Ada", "balance": 100}),
                json!({"owner": "Bob", "balance": 50}),
            ],
        },
        &store,
    )
    .await;
    assert_eq!(batch["inserted"], 2, "{batch}");
    let dup = dispatch(
        Command::BatchInsert {
            table: "dbc_tx_accounts".into(),
            records: vec![
                json!({"owner": "Cy", "balance": 1}),
                json!({"owner": "Ada", "balance": 1}),
            ],
        },
        &store,
    )
    .await;
    assert_eq!(dup["failed_record"], 1, "{dup}");
    let tx = |a: i64| TxStatement {
        sql: "UPDATE dbc_tx_accounts SET balance = balance + ?1 WHERE owner = ?2".into(),
        params: vec![json!(a), json!(if a > 0 { "Bob" } else { "Ada" })],
    };
    let failed = dispatch(
        Command::Transaction {
            statements: vec![tx(500), tx(-500)],
        },
        &store,
    )
    .await;
    assert_eq!(failed["failed_statement"], 1, "{failed}");
    let ok = dispatch(
        Command::Transaction {
            statements: vec![tx(30), tx(-30)],
        },
        &store,
    )
    .await;
    assert_eq!(ok["rows_affected"], json!([1, 1]), "{ok}");
    let q = dispatch(
        Command::Query {
            sql: "SELECT owner, balance FROM dbc_tx_accounts ORDER BY owner".into(),
        },
        &store,
    )
    .await;
    assert_eq!(q["rows"], json!([["Ada", 70], ["Bob", 80]]), "{q}");
    store.execute("DROP TABLE dbc_tx_accounts;")?;
    Ok(())
}

/// Table search and bound-parameter queries on a real server (scan path, ILIKE).
#[tokio::test]
#[ignore]
async fn postgres_text_search_and_query_params() -> TestResult {
    let store = DatabaseStore::connect_postgres(&url("DATABASECRAFT_TEST_PG_URL")?)?;
    store.execute(
        "DROP TABLE IF EXISTS \"dbc Search Notes\";
         CREATE TABLE \"dbc Search Notes\" (id SERIAL PRIMARY KEY, title TEXT, body VARCHAR(200), qty INTEGER, day DATE);
         INSERT INTO \"dbc Search Notes\" (title, body, qty, day) VALUES
           ('Invoice Graz', 'paid 100% in full', 5, '2026-01-02'),
           ('Invoice Wien', 'open since march', 7, NULL),
           ('Memo', 'nothing here', 9, NULL);",
    )?;
    let table = "dbc Search Notes".to_string();
    let search = |q: &str, limit: usize, offset: usize| Command::TextSearch {
        query: q.into(),
        table: Some(table.clone()),
        limit: Some(limit),
        offset: Some(offset),
    };
    let both = dispatch(search("invoice GRAZ", 10, 0), &store).await;
    assert_eq!(both["total_hits"], 1, "{both}");
    let group = &both["results"][0];
    assert_eq!(group["method"], "scan", "{both}");
    assert_eq!(group["hits"][0]["row"]["qty"], json!(5), "{both}");
    assert_eq!(
        group["hits"][0]["row"]["day"],
        json!("2026-01-02"),
        "{both}"
    );
    // '%' is a literal, not a wildcard; a quote cannot break out.
    let first = dispatch(search("inv*", 1, 0), &store).await;
    assert_eq!(first["results"][0]["has_more"], true, "{first}");
    let hostile = dispatch(
        search("x'; DROP TABLE \"dbc Search Notes\"; --", 10, 0),
        &store,
    )
    .await;
    assert_eq!(hostile["success"], true, "{hostile}");
    let index = dispatch(
        Command::TextIndex {
            table: table.clone(),
            columns: None,
            drop: false,
        },
        &store,
    )
    .await;
    assert_eq!(index["success"], false, "index is SQLite only: {index}");

    let q = store.query_params(
        "SELECT title, qty FROM \"dbc Search Notes\" WHERE qty > ?1 AND title ILIKE ?2 ORDER BY id",
        &[json!(5), json!("%wien%")],
    )?;
    assert_eq!(q.columns, vec!["title", "qty"]);
    assert_eq!(q.rows, vec![vec![json!("Invoice Wien"), json!(7)]]);
    store.execute("DROP TABLE \"dbc Search Notes\";")?;
    Ok(())
}

/// Every sslmode against a TLS server (certificate for `localhost`, signed by a private CA)
/// and a server without TLS. Needs:
///   DATABASECRAFT_TEST_PG_URL      server without TLS
///   DATABASECRAFT_TEST_PG_TLS_URL  server with TLS, host `localhost`, no query string
///   DATABASECRAFT_TEST_PG_CA       PEM file of the CA that signed its certificate
#[test]
#[ignore]
fn postgres_tls_modes() -> TestResult {
    let plain = url("DATABASECRAFT_TEST_PG_URL")?;
    let tls = url("DATABASECRAFT_TEST_PG_TLS_URL")?;
    let ca = url("DATABASECRAFT_TEST_PG_CA")?;
    let encrypted = |conn: &str| -> Result<serde_json::Value, Box<dyn std::error::Error>> {
        Ok(DatabaseStore::connect_postgres(conn)?.engine_info()?["tls"].clone())
    };
    assert_eq!(
        encrypted(&tls)?,
        json!(true),
        "default encrypts when offered"
    );
    assert_eq!(encrypted(&plain)?, json!(false), "default falls back");
    assert_eq!(encrypted(&format!("{tls}?sslmode=disable"))?, json!(false));
    assert_eq!(encrypted(&format!("{tls}?sslmode=require"))?, json!(true));
    assert!(
        encrypted(&format!("{plain}?sslmode=require")).is_err(),
        "require must never fall back to plain TCP"
    );
    // The private CA is not in the system store.
    assert!(encrypted(&format!("{tls}?sslmode=verify-full")).is_err());
    let with_ca = |mode: &str, base: &str| format!("{base}?sslmode={mode}&sslrootcert={ca}");
    assert_eq!(encrypted(&with_ca("verify-full", &tls))?, json!(true));
    // Right CA, wrong host name: verify-full refuses, verify-ca accepts.
    let by_ip = tls.replace("@localhost:", "@127.0.0.1:");
    assert_ne!(by_ip, tls, "the TLS URL must use the host name localhost");
    assert!(encrypted(&with_ca("verify-full", &by_ip)).is_err());
    assert_eq!(encrypted(&with_ca("verify-ca", &by_ip))?, json!(true));
    Ok(())
}

#[test]
fn bad_tls_settings_are_refused_before_connecting() {
    for (conn, needle) in [
        ("postgres://u:p@127.0.0.1:9/x?sslmode=maybe", "sslmode"),
        (
            "host=127.0.0.1 port=9 sslmode=verify-full sslrootcert='/no/such ca.pem'",
            "/no/such ca.pem",
        ),
    ] {
        let err = DatabaseStore::connect_postgres(conn)
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        assert!(err.contains(needle), "{conn}: {err}");
    }
}
