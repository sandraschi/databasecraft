//! Full-text search over existing tables: scan without setup, FTS5 index kept
//! current by triggers, odd table names, and nothing spliced into SQL.

use databasecraft_core::{dispatch, tools::call_tool, Command};
use databasecraft_store::DatabaseStore;
use serde_json::{json, Value};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn shop() -> Result<DatabaseStore, Box<dyn std::error::Error>> {
    let s = DatabaseStore::open_in_memory()?;
    s.execute(
        "CREATE TABLE customers (id INTEGER PRIMARY KEY, name TEXT, city TEXT, note TEXT);
         INSERT INTO customers VALUES
           (1, 'Anna Huber', 'Wien', 'pays early'),
           (2, 'Jörg Müller', 'Graz', 'wants invoice by mail'),
           (3, 'Ben Wien', 'Linz', '50% discount_code'),
           (4, 'Cleo', 'Wien', NULL);
         CREATE TABLE \"Order Items\" (code TEXT PRIMARY KEY, label TEXT, qty INTEGER);
         INSERT INTO \"Order Items\" VALUES ('A1', 'Invoice paper Wien', 3), ('B2', 'Stapler', 1);
         CREATE TABLE numbers (id INTEGER PRIMARY KEY, n INTEGER);
         INSERT INTO numbers VALUES (1, 42);
         CREATE TABLE tags (k TEXT PRIMARY KEY, v TEXT) WITHOUT ROWID;
         INSERT INTO tags VALUES ('wien', 'city tag');",
    )?;
    Ok(s)
}

async fn search(s: &DatabaseStore, q: &str, table: Option<&str>) -> Value {
    dispatch(
        Command::TextSearch {
            query: q.into(),
            table: table.map(str::to_string),
            limit: None,
            offset: None,
        },
        s,
    )
    .await
}

fn hits(res: &Value, table: &str) -> Vec<Value> {
    res["results"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|g| g["table"] == table)
        .and_then(|g| g["hits"].as_array().cloned())
        .unwrap_or_default()
}

fn names(hs: &[Value], col: &str) -> Vec<String> {
    hs.iter()
        .filter_map(|h| h["row"][col].as_str().map(str::to_string))
        .collect()
}

#[tokio::test]
async fn scan_finds_every_word_across_tables() -> TestResult {
    let s = shop()?;
    let res = search(&s, "wien", None).await;
    assert_eq!(res["success"], true, "{res}");
    // customers: city Wien (1, 4) and name "Ben Wien" (3); Order Items label; tags (WITHOUT ROWID scan).
    assert_eq!(
        names(&hits(&res, "customers"), "name"),
        ["Anna Huber", "Ben Wien", "Cleo"]
    );
    assert_eq!(names(&hits(&res, "Order Items"), "code"), ["A1"]);
    assert_eq!(names(&hits(&res, "tags"), "k"), ["wien"]);
    assert!(hits(&res, "numbers").is_empty());
    assert_eq!(res["tables_searched"], 4);

    // All words must appear (in any text column of the row).
    let both = search(&s, "invoice wien", None).await;
    assert!(hits(&both, "customers").is_empty(), "{both}");
    assert_eq!(names(&hits(&both, "Order Items"), "code"), ["A1"]);

    // Snippet brackets the first word.
    let h = hits(&search(&s, "mail", Some("customers")).await, "customers");
    assert_eq!(h[0]["snippet"], "wants invoice by [mail]");

    // LIKE wildcards in the text are literal, quotes are just text.
    assert_eq!(
        hits(&search(&s, "50", Some("customers")).await, "customers").len(),
        1
    );
    let pct = search(&s, "discount_code", Some("customers")).await;
    assert_eq!(names(&hits(&pct, "customers"), "name"), ["Ben Wien"]);
    let hostile = search(&s, "x'); DROP TABLE customers; --", None).await;
    assert_eq!(hostile["success"], true, "{hostile}");
    assert_eq!(s.list_tables()?.len(), 4);

    // Prefix and paging.
    let pre = search(&s, "inv*", Some("customers")).await;
    assert_eq!(names(&hits(&pre, "customers"), "name"), ["Jörg Müller"]);
    let page = dispatch(
        Command::TextSearch {
            query: "wien".into(),
            table: Some("customers".into()),
            limit: Some(2),
            offset: Some(0),
        },
        &s,
    )
    .await;
    assert_eq!(page["results"][0]["has_more"], true, "{page}");
    assert_eq!(search(&s, " ,; ", None).await["success"], false);
    assert_eq!(search(&s, "x", Some("nope")).await["success"], false);
    Ok(())
}

#[tokio::test]
async fn index_ranks_ignores_accents_and_stays_current() -> TestResult {
    let s = shop()?;
    let idx = dispatch(
        Command::TextIndex {
            table: "customers".into(),
            columns: None,
            drop: false,
        },
        &s,
    )
    .await;
    assert_eq!(idx["success"], true, "{idx}");
    assert_eq!(idx["columns"], json!(["name", "city", "note"]));
    assert_eq!(idx["rows_indexed"], 4);
    assert_eq!(s.list_tables()?.len(), 4, "index tables must stay hidden");

    let res = search(&s, "muller", Some("customers")).await;
    assert_eq!(res["results"][0]["method"], "index", "{res}");
    let h = hits(&res, "customers");
    assert_eq!(names(&h, "name"), ["Jörg Müller"]);
    assert_eq!(h[0]["snippet"], "Jörg [Müller]");
    assert!(h[0]["rank"].is_number());
    assert!(!h[0]["row"]
        .as_object()
        .ok_or("row")?
        .contains_key("_dbc_rank"));

    // Triggers: insert, update, delete are reflected without re-indexing.
    s.execute("INSERT INTO customers (name, city) VALUES ('Dora Mülleritsch', 'Wels');")?;
    s.execute("UPDATE customers SET city = 'Salzburg' WHERE id = 1;")?;
    s.execute("DELETE FROM customers WHERE id = 4;")?;
    assert_eq!(
        names(
            &hits(&search(&s, "mull*", Some("customers")).await, "customers"),
            "name"
        )
        .len(),
        2
    );
    assert_eq!(
        names(
            &hits(&search(&s, "wien", Some("customers")).await, "customers"),
            "name"
        ),
        ["Ben Wien"]
    );
    assert_eq!(
        names(
            &hits(
                &search(&s, "salzburg", Some("customers")).await,
                "customers"
            ),
            "name"
        ),
        ["Anna Huber"]
    );

    // Text-key table with a space in its name: indexed via rowid.
    let odd = dispatch(
        Command::TextIndex {
            table: "Order Items".into(),
            columns: Some(vec!["label".into()]),
            drop: false,
        },
        &s,
    )
    .await;
    assert_eq!(odd["success"], true, "{odd}");
    let r = search(&s, "paper", None).await;
    assert_eq!(names(&hits(&r, "Order Items"), "code"), ["A1"], "{r}");

    // WITHOUT ROWID: refused for indexing, still searchable by scan.
    let wr = dispatch(
        Command::TextIndex {
            table: "tags".into(),
            columns: None,
            drop: false,
        },
        &s,
    )
    .await;
    assert_eq!(wr["success"], false, "{wr}");
    assert_eq!(
        dispatch(
            Command::TextIndex {
                table: "numbers".into(),
                columns: None,
                drop: false
            },
            &s
        )
        .await["success"],
        false
    );

    // Drop: back to scanning, table untouched.
    let dropped = dispatch(
        Command::TextIndex {
            table: "customers".into(),
            columns: None,
            drop: true,
        },
        &s,
    )
    .await;
    assert_eq!(dropped["dropped"], true, "{dropped}");
    let after = search(&s, "graz", Some("customers")).await;
    assert_eq!(after["results"][0]["method"], "scan", "{after}");
    s.execute("INSERT INTO customers (name) VALUES ('after drop');")?;
    Ok(())
}

#[test]
fn mcp_tools() -> TestResult {
    let rt = tokio::runtime::Runtime::new()?;
    let s = shop()?;
    let ix = call_tool(
        &rt,
        &s,
        "db_text_index",
        &json!({"table": "customers", "columns": ["name"]}),
    );
    assert_eq!(ix["columns"], json!(["name"]), "{ix}");
    let r = call_tool(
        &rt,
        &s,
        "db_text_search",
        &json!({"query": "huber", "limit": 5}),
    );
    assert_eq!(r["total_hits"], 1, "{r}");
    let bad = call_tool(
        &rt,
        &s,
        "db_text_index",
        &json!({"table": "customers", "columns": ["nope"]}),
    );
    assert_eq!(bad["success"], false, "{bad}");
    Ok(())
}
