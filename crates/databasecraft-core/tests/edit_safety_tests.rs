//! Edits, transactions, imports and salvage must do what they report: one cell means one
//! row, a rollback really happened, and a rescue names what it could not save.

use databasecraft_core::{dispatch, Command, TxStatement};
use databasecraft_store::DatabaseStore;
use serde_json::{json, Value};
use std::path::PathBuf;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// A scratch directory that is removed again at the end of the test.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> std::io::Result<Self> {
        let dir = std::env::temp_dir().join(format!("dbcraft-edit-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }
    fn path(&self, name: &str) -> String {
        self.0.join(name).display().to_string()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn update(
    store: &DatabaseStore,
    table: &str,
    key: (&str, Value),
    col: &str,
    new_val: Value,
) -> Value {
    dispatch(
        Command::UpdateCell {
            table: table.to_string(),
            pk_col: key.0.to_string(),
            pk_val: key.1,
            col: col.to_string(),
            new_val,
        },
        store,
    )
    .await
}

fn rows(store: &DatabaseStore, sql: &str) -> Result<Value, Box<dyn std::error::Error>> {
    Ok(json!(store.query(sql)?.rows))
}

async fn salvage(store: &DatabaseStore, target: &str) -> Value {
    dispatch(
        Command::Repair {
            action: "salvage".to_string(),
            salvage_path: Some(target.to_string()),
        },
        store,
    )
    .await
}

#[tokio::test]
async fn an_edit_that_matches_several_rows_changes_none() -> TestResult {
    let store = DatabaseStore::open_in_memory()?;
    store.execute(
        "CREATE TABLE pair (x TEXT, y TEXT, v TEXT, PRIMARY KEY (x, y));
         INSERT INTO pair VALUES ('p', '1', 'one'), ('p', '2', 'two'), ('q', '1', 'three');",
    )?;
    let res = update(&store, "pair", ("x", json!("p")), "v", json!("CLOBBER")).await;
    assert_eq!(res["success"], false, "{res}");
    assert_eq!(
        rows(&store, "SELECT v FROM pair ORDER BY x, y")?,
        json!([["one"], ["two"], ["three"]])
    );
    // A first key part that names exactly one row is still that row.
    let res = update(&store, "pair", ("x", json!("q")), "v", json!("3")).await;
    assert_eq!(res["success"], true, "{res}");
    assert_eq!(res["rows_affected"], 1);
    Ok(())
}

#[tokio::test]
async fn an_edit_that_finds_no_row_is_a_failure() -> TestResult {
    let store = DatabaseStore::open_in_memory()?;
    store.execute("CREATE TABLE log (msg TEXT); INSERT INTO log VALUES ('a');")?;
    // No such row, and no such key column. SQLite reads an unknown quoted name as text, so
    // the second one used to match every row.
    for key in [json!(0), json!("id")] {
        let res = update(&store, "log", ("id", key), "msg", json!("b")).await;
        assert_eq!(res["success"], false, "{res}");
    }
    let res = update(&store, "log", ("msg", json!("zz")), "msg", json!("b")).await;
    assert_eq!(res["success"], false, "{res}");
    assert_eq!(rows(&store, "SELECT msg FROM log")?, json!([["a"]]));
    Ok(())
}

#[tokio::test]
async fn a_blob_is_not_overwritten_with_text() -> TestResult {
    let store = DatabaseStore::open_in_memory()?;
    store.execute(
        "CREATE TABLE pics (id INTEGER PRIMARY KEY, data BLOB);
         INSERT INTO pics VALUES (1, x'00ff');",
    )?;
    let res = update(&store, "pics", ("id", json!(1)), "data", json!("0x00fe")).await;
    assert_eq!(res["success"], false, "{res}");
    assert_eq!(
        rows(&store, "SELECT typeof(data), hex(data) FROM pics")?,
        json!([["blob", "00FF"]])
    );
    Ok(())
}

#[tokio::test]
async fn a_transaction_that_ends_itself_is_refused_before_it_starts() -> TestResult {
    for ending in [
        "COMMIT",
        "end;",
        "  -- done\n commit",
        "/* x */ ; ROLLBACK",
        "BEGIN",
        "SAVEPOINT a",
        "RELEASE a",
    ] {
        let store = DatabaseStore::open_in_memory()?;
        store.execute("CREATE TABLE t (id INTEGER PRIMARY KEY);")?;
        let stmt = |sql: &str| TxStatement {
            sql: sql.to_string(),
            params: Vec::new(),
        };
        let res = dispatch(
            Command::Transaction {
                statements: vec![
                    stmt("INSERT INTO t VALUES (1)"),
                    stmt(ending),
                    stmt("INSERT INTO nowhere VALUES (1)"),
                ],
            },
            &store,
        )
        .await;
        assert_eq!(res["success"], false, "{ending}: {res}");
        assert_eq!(res["failed_statement"], 1, "{ending}: {res}");
        assert_eq!(rows(&store, "SELECT * FROM t")?, json!([]), "{ending}");
    }
    Ok(())
}

#[test]
fn a_failed_import_leaves_no_open_transaction_and_no_rows() -> TestResult {
    let scratch = Scratch::new()?;
    let file = scratch.path("import.db");
    let store = DatabaseStore::open(&file)?;
    store.execute("CREATE TABLE city (name TEXT NOT NULL UNIQUE); CREATE TABLE later (x);")?;
    assert!(store
        .import_csv_str("city", "name\nWien\nGraz\nWien\n")
        .is_err());
    assert!(store
        .import_json_str("city", r#"[{"name":"Linz"},{"name":"Linz"}]"#)
        .is_err());
    store.execute("INSERT INTO later VALUES (1);")?;
    drop(store);
    let again = DatabaseStore::open(&file)?;
    assert_eq!(rows(&again, "SELECT x FROM later")?, json!([[1]]));
    assert_eq!(rows(&again, "SELECT name FROM city")?, json!([]));
    Ok(())
}

#[test]
fn csv_import_keeps_codes_and_phone_numbers() -> TestResult {
    let store = DatabaseStore::open_in_memory()?;
    store.import_csv_str(
        "people",
        "zip,phone,big,qty,price,mixed\n007,+436641234567,12345678901234567890,3,1.5,1.50\n1010,+43,1,4,2,x\n",
    )?;
    assert_eq!(
        rows(
            &store,
            "SELECT zip, phone, big, qty, price, mixed FROM people ORDER BY qty"
        )?,
        json!([
            [
                "007",
                "+436641234567",
                "12345678901234567890",
                3,
                1.5,
                "1.50"
            ],
            ["1010", "+43", "1", 4, 2.0, "x"]
        ])
    );
    Ok(())
}

#[tokio::test]
async fn salvage_of_a_healthy_file_copies_everything() -> TestResult {
    let scratch = Scratch::new()?;
    let src = DatabaseStore::open(scratch.path("src.db"))?;
    src.execute(
        "PRAGMA user_version = 7;
         CREATE TABLE child (id INTEGER PRIMARY KEY AUTOINCREMENT, p INTEGER REFERENCES parent(id),
                             n INTEGER DEFAULT 5 CHECK (n > 0), twice INTEGER AS (n * 2) STORED);
         CREATE TABLE parent (id INTEGER PRIMARY KEY, name TEXT UNIQUE);
         CREATE TABLE pair (x TEXT, y TEXT, v, PRIMARY KEY (x, y)) WITHOUT ROWID;
         CREATE TABLE \"Order Items\" (\"unit price\" REAL);
         CREATE INDEX child_p ON child(p);
         CREATE VIEW names AS SELECT name FROM parent;
         CREATE TABLE seen (what TEXT);
         CREATE TRIGGER noted AFTER INSERT ON parent BEGIN INSERT INTO seen VALUES (new.name); END;
         CREATE VIRTUAL TABLE docs USING fts5(body);
         INSERT INTO parent VALUES (1, 'a'), (2, 'b');
         INSERT INTO child (p) VALUES (1), (2), (2);
         DELETE FROM child WHERE id = 3;
         INSERT INTO pair VALUES ('p', '1', 1), ('p', '2', x'00ff');
         INSERT INTO \"Order Items\" VALUES (9.5);
         INSERT INTO docs VALUES ('hello world');",
    )?;
    let target = scratch.path("copy.db");
    let res = salvage(&src, &target).await;
    assert_eq!(res["success"], true, "{res}");
    assert_eq!(res["report"]["losses"], json!([]), "{res}");
    assert_eq!(res["report"]["final_health_status"], "HEALTHY", "{res}");

    let copy = DatabaseStore::open(&target)?;
    let schema = "SELECT type, name, sql FROM sqlite_master ORDER BY type, name";
    assert_eq!(rows(&copy, schema)?, rows(&src, schema)?);
    for sql in [
        "SELECT * FROM child ORDER BY id",
        "SELECT * FROM parent ORDER BY id",
        "SELECT x, y, hex(v), typeof(v) FROM pair ORDER BY x, y",
        "SELECT * FROM \"Order Items\"",
        "SELECT * FROM names ORDER BY 1",
        "SELECT * FROM seen ORDER BY 1",
        "SELECT rowid, body FROM docs WHERE docs MATCH 'hello'",
        "SELECT * FROM sqlite_sequence",
        "PRAGMA user_version",
    ] {
        assert_eq!(rows(&copy, sql)?, rows(&src, sql)?, "{sql}");
    }
    Ok(())
}

#[tokio::test]
async fn salvage_names_what_it_could_not_copy() -> TestResult {
    let scratch = Scratch::new()?;
    let file = scratch.path("src.db");
    let page = {
        let src = DatabaseStore::open(&file)?;
        src.execute(
            "PRAGMA journal_mode = DELETE;
             CREATE TABLE good (id INTEGER PRIMARY KEY); INSERT INTO good VALUES (1), (2), (3);
             CREATE TABLE lost (id INTEGER PRIMARY KEY, t TEXT); INSERT INTO lost VALUES (1, 'x');",
        )?;
        let r = rows(
            &src,
            "SELECT rootpage, (SELECT page_size FROM pragma_page_size)
             FROM sqlite_master WHERE name = 'lost'",
        )?;
        (r[0][0].as_u64().ok_or("page")? - 1) * r[0][1].as_u64().ok_or("size")?
    };
    let mut bytes = std::fs::read(&file)?;
    let at = usize::try_from(page)?;
    bytes[at..at + 100].fill(0xAA);
    std::fs::write(&file, bytes)?;

    let src = DatabaseStore::open(&file)?;
    let target = scratch.path("copy.db");
    let res = salvage(&src, &target).await;
    let losses = res["report"]["losses"].to_string();
    assert!(losses.contains("lost"), "{res}");
    assert!(!losses.contains("good"), "{res}");
    assert_eq!(res["report"]["final_health_status"], "INCOMPLETE", "{res}");
    let copy = DatabaseStore::open(&target)?;
    assert_eq!(rows(&copy, "SELECT count(*) FROM good")?, json!([[3]]));
    Ok(())
}

#[tokio::test]
async fn salvage_never_writes_into_an_existing_file() -> TestResult {
    let scratch = Scratch::new()?;
    let target = scratch.path("mine.db");
    {
        let mine = DatabaseStore::open(&target)?;
        mine.execute("CREATE TABLE t (x INTEGER); INSERT INTO t VALUES (1);")?;
    }
    let src = DatabaseStore::open_in_memory()?;
    src.execute("CREATE TABLE t (x INTEGER); INSERT INTO t VALUES (2);")?;
    let res = salvage(&src, &target).await;
    assert_eq!(res["success"], false, "{res}");
    let mine = DatabaseStore::open(&target)?;
    assert_eq!(rows(&mine, "SELECT x FROM t")?, json!([[1]]));
    Ok(())
}

#[tokio::test]
async fn salvage_says_when_the_source_has_damaged_pages() -> TestResult {
    let scratch = Scratch::new()?;
    let file = scratch.path("src.db");
    let page = {
        let src = DatabaseStore::open(&file)?;
        src.execute(
            "PRAGMA journal_mode = DELETE; CREATE TABLE t (id INTEGER PRIMARY KEY, x TEXT);
             INSERT INTO t WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 20)
             SELECT i, 'row' || i FROM n;",
        )?;
        let r = rows(
            &src,
            "SELECT rootpage, (SELECT page_size FROM pragma_page_size)
             FROM sqlite_master WHERE name = 't'",
        )?;
        (r[0][0].as_u64().ok_or("page")? - 1) * r[0][1].as_u64().ok_or("size")?
    };
    // The page now claims to hold 5 rows, which reads without any error.
    let mut bytes = std::fs::read(&file)?;
    let at = usize::try_from(page)? + 3;
    bytes[at..at + 2].copy_from_slice(&[0, 5]);
    std::fs::write(&file, bytes)?;

    let src = DatabaseStore::open(&file)?;
    let res = salvage(&src, &scratch.path("copy.db")).await;
    assert_ne!(res["report"]["losses"], json!([]), "{res}");
    assert_eq!(res["report"]["final_health_status"], "INCOMPLETE", "{res}");
    Ok(())
}

#[tokio::test]
async fn salvage_reads_the_table_and_not_a_stale_index() -> TestResult {
    let scratch = Scratch::new()?;
    let src = DatabaseStore::open(scratch.path("src.db"))?;
    src.execute(
        "CREATE TABLE t (id INTEGER PRIMARY KEY, a TEXT, g TEXT AS (a || 'x'));
         INSERT INTO t (a) VALUES ('a'), ('b');
         CREATE INDEX ix ON t (a);
         PRAGMA writable_schema = ON;
         UPDATE sqlite_master SET sql = 'CREATE INDEX ix ON t (a) WHERE id < 3' WHERE name = 'ix';
         PRAGMA writable_schema = RESET;
         INSERT INTO t (a) VALUES ('c'), ('d');
         PRAGMA writable_schema = ON;
         UPDATE sqlite_master SET sql = 'CREATE INDEX ix ON t (a)' WHERE name = 'ix';
         PRAGMA writable_schema = RESET;",
    )?;
    let target = scratch.path("copy.db");
    let res = salvage(&src, &target).await;
    assert_eq!(res["report"]["losses"], json!([]), "{res}");
    let copy = DatabaseStore::open(&target)?;
    assert_eq!(
        rows(&copy, "SELECT count(*) FROM t NOT INDEXED")?,
        json!([[4]])
    );
    Ok(())
}

#[tokio::test]
async fn salvage_counts_rows_that_a_conflict_clause_would_drop() -> TestResult {
    for clause in ["IGNORE", "ROLLBACK", "REPLACE"] {
        let scratch = Scratch::new()?;
        let src = DatabaseStore::open(scratch.path("src.db"))?;
        src.execute(&format!(
            "CREATE TABLE t (id INTEGER PRIMARY KEY, x TEXT);
             INSERT INTO t VALUES (1, 'a'), (2, NULL), (3, 'c');
             PRAGMA writable_schema = ON;
             UPDATE sqlite_master SET sql =
               'CREATE TABLE t (id INTEGER PRIMARY KEY, x TEXT NOT NULL ON CONFLICT {clause})'
             WHERE name = 't';
             PRAGMA writable_schema = RESET;"
        ))?;
        let target = scratch.path("copy.db");
        let res = salvage(&src, &target).await;
        assert_eq!(res["success"], true, "{clause}: {res}");
        let losses = res["report"]["losses"].to_string();
        assert!(losses.contains("1 rows not copied"), "{clause}: {res}");
        let action = res["report"]["action_taken"].to_string();
        assert!(action.contains("recovered 2 rows"), "{clause}: {res}");
        let copy = DatabaseStore::open(&target)?;
        assert_eq!(rows(&copy, "SELECT count(*) FROM t")?, json!([[2]]));
    }
    Ok(())
}

#[test]
fn csv_numbers_stay_numbers_in_a_column_without_a_type() -> TestResult {
    let store = DatabaseStore::open_in_memory()?;
    store.execute(
        "CREATE TABLE ex (id INTEGER PRIMARY KEY, amount, note TEXT);
         INSERT INTO ex VALUES (1, 100, 'x');",
    )?;
    store.import_csv_str("ex", "amount,note\n9,007\n250,5\n007,a\n1.5,b\n")?;
    assert_eq!(
        rows(
            &store,
            "SELECT amount, typeof(amount), note FROM ex ORDER BY id"
        )?,
        json!([
            [100, "integer", "x"],
            [9, "integer", "007"],
            [250, "integer", "5"],
            ["007", "text", "a"],
            [1.5, "real", "b"]
        ])
    );
    Ok(())
}

#[tokio::test]
async fn a_view_is_refused_before_a_trigger_can_write() -> TestResult {
    for temp in ["", "TEMP"] {
        let store = DatabaseStore::open_in_memory()?;
        store.execute(&format!(
            "CREATE TABLE t (id INTEGER PRIMARY KEY, n TEXT); INSERT INTO t VALUES (1, 'a');
         CREATE {temp} VIEW v AS SELECT id, n FROM t;
         CREATE {temp} TRIGGER tv INSTEAD OF UPDATE ON v
         BEGIN UPDATE t SET n = new.n WHERE id = old.id; END;"
        ))?;
        let res = update(&store, "v", ("id", json!(1)), "n", json!("b")).await;
        assert_eq!(res["success"], false, "{res}");
        assert!(res.to_string().contains("view"), "{res}");
        assert_eq!(rows(&store, "SELECT n FROM t")?, json!([["a"]]));
    }
    Ok(())
}

#[test]
fn csv_codes_stay_text_in_a_column_without_a_type() -> TestResult {
    let store = DatabaseStore::open_in_memory()?;
    store.execute("CREATE TABLE ex (id INTEGER PRIMARY KEY, code)")?;
    store.import_csv_str("ex", "code\n12E4\n1e999\n0.12345678901234567890\n-2.5\n")?;
    assert_eq!(
        rows(&store, "SELECT code FROM ex ORDER BY id")?,
        json!([["12E4"], ["1e999"], ["0.12345678901234567890"], [-2.5]])
    );
    Ok(())
}
