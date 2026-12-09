//! NLQ through a local model: exercised against a tiny fake Ollama HTTP server, so the
//! real HTTP path, prompt round trip, SQLite validation, retry and fallback are tested
//! without depending on which models are installed. A live test against a real Ollama
//! is `#[ignore]`d (run with `cargo test -- --ignored live_ollama`).

use databasecraft_core::{dispatch, Command};
use databasecraft_store::DatabaseStore;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex, OnceLock};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Env vars are process-wide: serialize the tests that set them. An async mutex,
/// because the guard is held across `dispatch(...).await`.
fn env_lock() -> &'static tokio::sync::Mutex<()> {
    static LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

/// Serve canned replies: `/api/tags` returns `models`; each `/api/chat` pops the next
/// `chat_replies` entry. Records every chat request body.
fn fake_ollama(models: Vec<&str>, chat_replies: Vec<Value>) -> (String, Arc<Mutex<Vec<Value>>>) {
    let listener = match TcpListener::bind("127.0.0.1:0") {
        Ok(l) => l,
        Err(e) => panic_free_abort(&format!("bind failed: {e}")),
    };
    let addr = listener
        .local_addr()
        .map(|a| a.to_string())
        .unwrap_or_default();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let seen_srv = seen.clone();
    let replies = Arc::new(Mutex::new(chat_replies));
    let tags = json!({ "models": models.iter().map(|m| json!({"name": m})).collect::<Vec<_>>() });
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut reader = BufReader::new(match stream.try_clone() {
                Ok(s) => s,
                Err(_) => continue,
            });
            let mut request_line = String::new();
            if reader.read_line(&mut request_line).is_err() {
                continue;
            }
            let mut content_length = 0usize;
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).is_err() || line == "\r\n" || line.is_empty() {
                    break;
                }
                let lower = line.to_ascii_lowercase();
                if let Some(v) = lower.strip_prefix("content-length:") {
                    content_length = v.trim().parse().unwrap_or(0);
                }
            }
            let mut body = vec![0u8; content_length];
            let _ = reader.read_exact(&mut body);
            let payload = if request_line.starts_with("GET /api/tags") {
                tags.clone()
            } else if request_line.starts_with("POST /api/chat") {
                if let Ok(v) = serde_json::from_slice::<Value>(&body) {
                    if let Ok(mut s) = seen_srv.lock() {
                        s.push(v);
                    }
                }
                let content = replies
                    .lock()
                    .ok()
                    .and_then(|mut r| {
                        if r.is_empty() {
                            None
                        } else {
                            Some(r.remove(0))
                        }
                    })
                    .unwrap_or_else(|| json!({"sql": "", "explanation": ""}));
                json!({ "message": { "role": "assistant", "content": content.to_string() } })
            } else {
                json!({ "error": "not found" })
            };
            let text = payload.to_string();
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                text.len(),
                text
            );
        }
    });
    (format!("http://{addr}"), seen)
}

fn panic_free_abort(msg: &str) -> ! {
    eprintln!("{msg}");
    std::process::exit(2)
}

fn seeded_store() -> Result<DatabaseStore, Box<dyn std::error::Error>> {
    let store = DatabaseStore::open_in_memory()?;
    store.execute(
        "CREATE TABLE customers (id INTEGER PRIMARY KEY, name TEXT NOT NULL, city TEXT);
         CREATE TABLE orders (id INTEGER PRIMARY KEY, customer_id INTEGER REFERENCES customers(id), total REAL);
         INSERT INTO customers (name, city) VALUES ('Ada', 'Wien'), ('Bob', 'Graz');
         INSERT INTO orders (customer_id, total) VALUES (1, 10.0), (1, 20.0), (2, 5.0);",
    )?;
    Ok(store)
}

fn set_env(url: &str, model: Option<&str>) {
    std::env::set_var("DATABASECRAFT_OLLAMA_URL", url);
    match model {
        Some(m) => std::env::set_var("DATABASECRAFT_NLQ_MODEL", m),
        None => std::env::remove_var("DATABASECRAFT_NLQ_MODEL"),
    }
    std::env::remove_var("DATABASECRAFT_NLQ_ENGINE");
}

#[tokio::test]
async fn model_sql_is_validated_and_labelled() -> TestResult {
    let _g = env_lock().lock().await;
    let (url, seen) = fake_ollama(
        vec!["nomic-embed-text:latest", "qwen2.5-coder:7b"],
        vec![json!({
            "sql": "```sql\nSELECT c.name, SUM(o.total) AS spent FROM customers c JOIN orders o ON o.customer_id = c.id GROUP BY c.name;\n```",
            "explanation": "Total spent per customer."
        })],
    );
    set_env(&url, None);
    let store = seeded_store()?;
    let res = dispatch(
        Command::AiNlToSql {
            prompt: "how much did each customer spend".to_string(),
            engine: None,
        },
        &store,
    )
    .await;
    assert_eq!(res["success"], true, "{res}");
    assert_eq!(res["engine"], "llm");
    assert_eq!(
        res["model"], "qwen2.5-coder:7b",
        "embedding model must not be picked"
    );
    assert_eq!(res["validated"], true);
    assert_eq!(res["read_only"], true);
    assert_eq!(res["target_table"], "customers");
    assert!(!res["sql"].as_str().unwrap_or("").contains("```"));

    // The schema went to the model, internal tables did not.
    let requests = seen.lock().map_err(|e| e.to_string())?;
    let user_msg = requests[0]["messages"][1]["content"].as_str().unwrap_or("");
    assert!(user_msg.contains("table \"orders\""));
    assert!(user_msg.contains("foreign key: orders.customer_id -> customers.id"));
    assert_eq!(requests[0]["format"], "json");
    Ok(())
}

#[tokio::test]
async fn bad_sql_gets_one_retry_with_sqlite_error() -> TestResult {
    let _g = env_lock().lock().await;
    let (url, seen) = fake_ollama(
        vec!["gemma4:12b"],
        vec![
            json!({"sql": "SELECT nam FROM customers", "explanation": "typo"}),
            json!({"sql": "SELECT name FROM customers", "explanation": "fixed"}),
        ],
    );
    set_env(&url, None);
    let store = seeded_store()?;
    let res = dispatch(
        Command::AiNlToSql {
            prompt: "list customer names".to_string(),
            engine: Some("llm".to_string()),
        },
        &store,
    )
    .await;
    assert_eq!(res["success"], true, "{res}");
    assert_eq!(res["sql"], "SELECT name FROM customers");
    let requests = seen.lock().map_err(|e| e.to_string())?;
    assert_eq!(requests.len(), 2);
    let retry_msg = requests[1]["messages"][1]["content"].as_str().unwrap_or("");
    assert!(
        retry_msg.contains("no such column"),
        "retry must carry the SQLite error: {retry_msg}"
    );
    Ok(())
}

#[tokio::test]
async fn write_statements_are_flagged() -> TestResult {
    let _g = env_lock().lock().await;
    let (url, _seen) = fake_ollama(
        vec!["gemma4:12b"],
        vec![
            json!({"sql": "DELETE FROM orders WHERE total < 6", "explanation": "remove small orders"}),
        ],
    );
    set_env(&url, None);
    let store = seeded_store()?;
    let res = dispatch(
        Command::AiNlToSql {
            prompt: "delete orders under 6".to_string(),
            engine: Some("llm".to_string()),
        },
        &store,
    )
    .await;
    assert_eq!(res["read_only"], false, "{res}");
    // Only compiled, never executed: all 3 orders still there.
    let count = store.query("SELECT COUNT(*) FROM orders;")?;
    assert_eq!(count.rows[0][0], json!(3));
    Ok(())
}

#[tokio::test]
async fn multiple_statements_are_rejected() -> TestResult {
    let _g = env_lock().lock().await;
    let (url, _seen) = fake_ollama(
        vec!["gemma4:12b"],
        vec![
            json!({"sql": "SELECT 1; DROP TABLE orders", "explanation": "x"}),
            json!({"sql": "SELECT 1; DROP TABLE orders", "explanation": "x"}),
        ],
    );
    set_env(&url, None);
    let store = seeded_store()?;
    let res = dispatch(
        Command::AiNlToSql {
            prompt: "anything".to_string(),
            engine: Some("llm".to_string()),
        },
        &store,
    )
    .await;
    assert_eq!(res["success"], false, "{res}");
    assert!(store.list_tables()?.contains(&"orders".to_string()));
    Ok(())
}

#[tokio::test]
async fn auto_falls_back_to_keywords_with_reason() -> TestResult {
    let _g = env_lock().lock().await;
    // Nothing listens on this port.
    set_env("http://127.0.0.1:9", None);
    let store = seeded_store()?;
    let res = dispatch(
        Command::AiNlToSql {
            prompt: "customers".to_string(),
            engine: Some("auto".to_string()),
        },
        &store,
    )
    .await;
    assert_eq!(res["success"], true, "{res}");
    assert_eq!(res["engine"], "keyword");
    assert!(res["fallback_reason"]
        .as_str()
        .unwrap_or("")
        .contains("not reachable"));

    let strict = dispatch(
        Command::AiNlToSql {
            prompt: "customers".to_string(),
            engine: Some("llm".to_string()),
        },
        &store,
    )
    .await;
    assert_eq!(
        strict["success"], false,
        "llm-only must not silently fall back: {strict}"
    );
    Ok(())
}

#[tokio::test]
async fn only_cloud_models_means_no_model() -> TestResult {
    let _g = env_lock().lock().await;
    let (url, seen) = fake_ollama(vec!["kimi-k2.6:cloud", "nomic-embed-text:latest"], vec![]);
    set_env(&url, None);
    let store = seeded_store()?;
    let res = dispatch(
        Command::AiNlToSql {
            prompt: "customers".to_string(),
            engine: None,
        },
        &store,
    )
    .await;
    assert_eq!(res["engine"], "keyword", "{res}");
    assert!(
        seen.lock().map_err(|e| e.to_string())?.is_empty(),
        "nothing may be sent to a cloud model"
    );
    Ok(())
}

/// Real Ollama on this machine. `cargo test -p databasecraft-core -- --ignored live_ollama`
#[tokio::test]
#[ignore]
async fn live_ollama() -> TestResult {
    let _g = env_lock().lock().await;
    std::env::remove_var("DATABASECRAFT_OLLAMA_URL");
    std::env::remove_var("DATABASECRAFT_NLQ_ENGINE");
    let store = seeded_store()?;
    let res = dispatch(
        Command::AiNlToSql {
            prompt: "which city has the customer with the highest total order value".to_string(),
            engine: Some("llm".to_string()),
        },
        &store,
    )
    .await;
    println!("{}", serde_json::to_string_pretty(&res)?);
    assert_eq!(res["success"], true);
    assert_eq!(res["validated"], true);
    let sql = res["sql"].as_str().unwrap_or("");
    let rows = store.query(sql)?;
    println!("rows: {:?}", rows.rows);
    assert!(rows
        .rows
        .iter()
        .any(|r| r.iter().any(|v| v == &json!("Wien"))));
    Ok(())
}
