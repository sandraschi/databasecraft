//! Live control channel: newline-delimited JSON-RPC on 127.0.0.1:<port> for
//! cross-craft orchestration. It reads the active database per request, so a
//! database switched in the window is the one the socket talks to. Closed unless the window
//! is started with `--control`, and a client must send the token first (`control_auth`).

use crate::gui::SharedStore;
use databasecraft_core::{control_auth, dispatch, Command, APP_VERSION};
use serde_json::Value;
use tokio::runtime::Runtime;

/// Newest MCP revision this server speaks.
pub(crate) const PROTOCOL_VERSION: &str = "2026-07-28";
/// Revisions this server can answer in. On `initialize` the client's requested version is
/// echoed when listed, else [`PROTOCOL_VERSION`] (MCP version negotiation, as in devcraft).
/// Claude Code rejected a fixed 2026-07-28 reply ("protocol version is not supported"), BUG-098.
pub(crate) const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &[
    PROTOCOL_VERSION,
    "2025-11-25",
    "2025-06-18",
    "2025-03-26",
    "2024-11-05",
];

pub(crate) fn negotiate_protocol(params: Option<&serde_json::Value>) -> &'static str {
    let asked = params
        .and_then(|p| p.get("protocolVersion"))
        .and_then(serde_json::Value::as_str);
    SUPPORTED_PROTOCOL_VERSIONS
        .iter()
        .copied()
        .find(|v| Some(*v) == asked)
        .unwrap_or(PROTOCOL_VERSION)
}

/// Start the listener on the runtime; a port already in use is logged, not fatal.
pub fn spawn(rt: &Runtime, shared: SharedStore, port: u16) {
    rt.spawn(async move {
        let addr = format!("127.0.0.1:{port}");
        let listener = match tokio::net::TcpListener::bind(&addr).await {
            Ok(l) => l,
            Err(e) => {
                eprintln!("[databasecraft-app] Warning: Could not bind control port {addr}: {e}");
                return;
            }
        };

        // Only now: a second window must not replace the token of the one that has the port.
        let token = format!("{}{}", uuid::Uuid::new_v4(), uuid::Uuid::new_v4());
        let saved = control_auth::token_file(port)
            .ok_or_else(|| std::io::Error::other("no settings folder"))
            .and_then(|file| control_auth::save_token(&file, &token).map(|()| file));
        match saved {
            Ok(file) => eprintln!(
                "[databasecraft-app] Live control channel on {addr}, token in {}",
                file.display()
            ),
            Err(e) => {
                eprintln!("[databasecraft-app] Control channel closed: cannot save its token: {e}");
                return;
            }
        }
        serve(listener, shared, token).await;
    });
}

/// Answer connections until the listener fails.
pub(crate) async fn serve(listener: tokio::net::TcpListener, shared: SharedStore, token: String) {
    loop {
        let (mut socket, _) = match listener.accept().await {
            Ok(conn) => conn,
            Err(_) => break,
        };
        let shared = shared.clone();
        let token = token.clone();

        tokio::spawn(async move {
            use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
            let (reader, mut writer) = socket.split();
            let mut reader = BufReader::new(reader);

            let mut first = String::new();
            let mut start = (&mut reader).take(1024);
            let greeting = start.read_line(&mut first);
            let wait = std::time::Duration::from_secs(5);
            let read = matches!(tokio::time::timeout(wait, greeting).await, Ok(Ok(_)));
            if !read || !control_auth::accepts(&first, &token) {
                let _ = writer.write_all(b"{\"error\":\"token required\"}\n").await;
                return;
            }
            if writer.write_all(b"{\"auth\":\"ok\"}\n").await.is_err() {
                return;
            }
            let mut lines = reader.lines();

            while let Ok(Some(line)) = lines.next_line().await {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                // Resolve the active database per request (the GUI may have switched it).
                let current = shared.read().ok().map(|guard| guard.clone());
                let Some(store) = current else {
                    let _ = writer
                        .write_all(b"{\"error\":\"active database handle unavailable\"}\n")
                        .await;
                    break;
                };

                let resp = if let Ok(req) = serde_json::from_str::<Value>(trimmed) {
                    let method = req["method"].as_str().unwrap_or("");
                    let id = req.get("id").cloned();
                    match method {
                        "initialize" => serde_json::json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "result": {
                                "protocolVersion": negotiate_protocol(req.get("params")),
                                "capabilities": { "tools": { "listChanged": false } },
                                "serverInfo": { "name": databasecraft_core::APP_NAME, "version": APP_VERSION }
                            }
                        }),
                        "ping" => serde_json::json!({ "jsonrpc": "2.0", "id": id, "result": {} }),
                        "tools/list" => serde_json::json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "result": {
                                "tools": [
                                    { "name": "db_status", "description": "Status & tables count", "inputSchema": { "type": "object" } },
                                    { "name": "db_query", "description": "Execute SQL", "inputSchema": { "type": "object", "properties": { "sql": { "type": "string" } }, "required": ["sql"] } },
                                    { "name": "db_seed_demo", "description": "Seed demo dataset", "inputSchema": { "type": "object", "properties": { "name": { "type": "string" } }, "required": ["name"] } }
                                ]
                            }
                        }),
                        "tools/call" => {
                            let params = req.get("params").cloned().unwrap_or(Value::Null);
                            let tool_name = params["name"].as_str().unwrap_or("");
                            let args = params
                                .get("arguments")
                                .cloned()
                                .unwrap_or(serde_json::json!({}));
                            let cmd = match tool_name {
                                "db_status" => Some(Command::Status),
                                "db_query" => Some(Command::Query {
                                    sql: args["sql"].as_str().unwrap_or("").to_string(),
                                }),
                                "db_seed_demo" => Some(Command::SeedDemo {
                                    name: args["name"].as_str().unwrap_or("").to_string(),
                                }),
                                _ => None,
                            };
                            let res = match cmd {
                                Some(c) => dispatch(c, &store).await,
                                None => {
                                    serde_json::json!({ "success": false, "error": format!("Tool '{tool_name}' not wired on live control socket") })
                                }
                            };
                            serde_json::json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": { "content": [{ "type": "text", "text": res.to_string() }], "isError": false }
                            })
                        }
                        _ => {
                            if let Ok(cmd) = serde_json::from_value::<Command>(req.clone()) {
                                dispatch(cmd, &store).await
                            } else {
                                serde_json::json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": "Method not found" } })
                            }
                        }
                    }
                } else {
                    serde_json::json!({ "error": "invalid json" })
                };

                let out_line = format!("{}\n", resp);
                if writer.write_all(out_line.as_bytes()).await.is_err() {
                    break;
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initialize_echoes_a_supported_client_version() {
        let p = |v: &str| serde_json::json!({ "protocolVersion": v });
        assert_eq!(negotiate_protocol(Some(&p("2024-11-05"))), "2024-11-05");
        assert_eq!(negotiate_protocol(Some(&p("2025-06-18"))), "2025-06-18");
        assert_eq!(negotiate_protocol(Some(&p("1999-01-01"))), PROTOCOL_VERSION);
        assert_eq!(negotiate_protocol(None), PROTOCOL_VERSION);
    }
}
