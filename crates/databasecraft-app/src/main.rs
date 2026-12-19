//! L3 DatabaseCraft Native Desktop Application.
//!
//! Follows the ArtCraft in-process architecture:
//! - Direct in-process calls to `databasecraft_core::dispatch`
//! - Zero WebView2 / HTML / JS / CSS cruft
//! - Headless `--smoke` CI verification mode
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::unimplemented)]
#![deny(clippy::todo)]

mod chat_dock;
mod dashboard;
mod gui;
mod recent;

use clap::Parser;
use databasecraft_core::{dispatch, Command, APP_VERSION, CONTROL_PORT};
use databasecraft_store::DatabaseStore;
use eframe::egui;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::runtime::Runtime;

#[derive(Parser, Debug)]
#[command(
    name = "databasecraft",
    about = "DatabaseCraft: Pure-Rust Relational Database and Form Designer",
    version = APP_VERSION
)]
struct Args {
    /// Path to a .dbcraft or .sqlite database file
    #[arg(short, long)]
    file: Option<PathBuf>,

    /// Run smoke test without opening an interactive GUI window (CI verification)
    #[arg(long)]
    smoke: bool,

    /// Bind control port for cross-craft orchestration (default: 14113)
    #[arg(long, default_value_t = CONTROL_PORT)]
    control: u16,
}

pub struct AppState {
    pub store: DatabaseStore,
}

impl AppState {
    pub fn new_in_memory() -> Result<Self, databasecraft_store::StoreError> {
        let store = DatabaseStore::open_in_memory()?;
        Ok(Self { store })
    }

    pub fn new_with_file(path: &std::path::Path) -> Result<Self, databasecraft_store::StoreError> {
        let store = DatabaseStore::open(path)?;
        Ok(Self { store })
    }

    pub async fn execute_command(&self, cmd: Command) -> Value {
        dispatch(cmd, &self.store).await
    }
}

/// Newest MCP revision this server speaks.
const PROTOCOL_VERSION: &str = "2026-07-28";
/// Revisions this server can answer in. On `initialize` the client's requested version is
/// echoed when listed, else [`PROTOCOL_VERSION`] (MCP version negotiation, as in devcraft).
/// Claude Code rejected a fixed 2026-07-28 reply ("protocol version is not supported"), BUG-098.
const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &[
    PROTOCOL_VERSION,
    "2025-11-25",
    "2025-06-18",
    "2025-03-26",
    "2024-11-05",
];

fn negotiate_protocol(params: Option<&serde_json::Value>) -> &'static str {
    let asked = params
        .and_then(|p| p.get("protocolVersion"))
        .and_then(serde_json::Value::as_str);
    SUPPORTED_PROTOCOL_VERSIONS
        .iter()
        .copied()
        .find(|v| Some(*v) == asked)
        .unwrap_or(PROTOCOL_VERSION)
}

fn main() {
    let args = Args::parse();
    let rt = match Runtime::new() {
        Ok(r) => r,
        Err(e) => {
            eprintln!("[databasecraft] Failed to create tokio runtime: {e}");
            std::process::exit(1);
        }
    };

    let app_state = match args.file {
        Some(ref path) => match AppState::new_with_file(path) {
            Ok(s) => s,
            Err(e) => {
                eprintln!(
                    "[databasecraft] Could not open database file {:?}: {e}",
                    path
                );
                std::process::exit(1);
            }
        },
        None => match AppState::new_in_memory() {
            Ok(s) => s,
            Err(e) => {
                eprintln!("[databasecraft] Could not open in-memory store: {e}");
                std::process::exit(1);
            }
        },
    };

    if args.smoke {
        println!("[databasecraft-app] Running headless smoke verification...");
        let status = rt.block_on(app_state.execute_command(Command::Status));
        println!("[databasecraft-app] Smoke OK: {status}");
        println!(
            "[databasecraft-app] Registered control port: {}",
            args.control
        );
        return;
    }

    println!("============================================================");
    println!("DatabaseCraft v{APP_VERSION} (ArtCraft Suite)");
    println!(
        "Control Port: {} | Launching egui native GUI...",
        args.control
    );
    println!("============================================================");

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(format!("DatabaseCraft v{APP_VERSION}"))
            .with_inner_size([1120.0, 740.0])
            .with_min_inner_size([720.0, 480.0]),
        ..Default::default()
    };

    let rt_arc = Arc::new(rt);
    let store_arc = Arc::new(app_state.store);
    let db_label = match args.file {
        Some(ref p) => p.display().to_string(),
        None => "in-memory database".to_string(),
    };
    // One handle for the active database: File > Open in the GUI swaps it, and the
    // control port reads it per request, so both always see the same database.
    let shared_store: gui::SharedStore = Arc::new(std::sync::RwLock::new(store_arc.clone()));

    // Spawn Plane 2 Live Control Channel Listener
    let control_port = args.control;
    let control_store = shared_store.clone();
    rt_arc.spawn(async move {
        let addr = format!("127.0.0.1:{control_port}");
        let listener = match tokio::net::TcpListener::bind(&addr).await {
            Ok(l) => {
                eprintln!("[databasecraft-app] Live control channel listening on {addr}");
                l
            }
            Err(e) => {
                eprintln!("[databasecraft-app] Warning: Could not bind control port {addr}: {e}");
                return;
            }
        };

        loop {
            let (mut socket, _) = match listener.accept().await {
                Ok(conn) => conn,
                Err(_) => break,
            };
            let shared = control_store.clone();

            tokio::spawn(async move {
                use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
                let (reader, mut writer) = socket.split();
                let mut lines = BufReader::new(reader).lines();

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
                                let args = params.get("arguments").cloned().unwrap_or(serde_json::json!({}));
                                let cmd = match tool_name {
                                    "db_status" => Some(Command::Status),
                                    "db_query" => Some(Command::Query { sql: args["sql"].as_str().unwrap_or("").to_string() }),
                                    "db_seed_demo" => Some(Command::SeedDemo { name: args["name"].as_str().unwrap_or("").to_string() }),
                                    _ => None,
                                };
                                let res = match cmd {
                                    Some(c) => dispatch(c, &store).await,
                                    None => serde_json::json!({ "success": false, "error": format!("Tool '{tool_name}' not wired on live control socket") }),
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
    });

    let res = eframe::run_native(
        "DatabaseCraft",
        native_options,
        Box::new(move |cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::light());
            Ok(Box::new(
                gui::DatabaseCraftGui::new(store_arc, rt_arc)
                    .with_shared_store(shared_store)
                    .with_persisted_recents()
                    .with_db_label(db_label),
            ))
        }),
    );
    if let Err(e) = res {
        eprintln!("[databasecraft] eframe runtime error: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use databasecraft_core::APP_NAME;

    #[tokio::test]
    async fn test_in_process_gui_parity() -> Result<(), Box<dyn std::error::Error>> {
        let state = AppState::new_in_memory()?;
        let gui_res = state.execute_command(Command::Status).await;
        let direct_res = dispatch(Command::Status, &state.store).await;

        assert_eq!(gui_res, direct_res);
        assert_eq!(gui_res["app"], APP_NAME);
        assert_eq!(gui_res["control_port"], CONTROL_PORT);
        Ok(())
    }

    #[test]
    fn test_canvas_gui_integration() -> Result<(), Box<dyn std::error::Error>> {
        use databasecraft_core::canvas::AggFunc;

        let store = Arc::new(DatabaseStore::open_in_memory()?);
        let rt = Arc::new(tokio::runtime::Runtime::new()?);
        rt.block_on(dispatch(
            Command::SeedDemo {
                name: "ecommerce".to_string(),
            },
            &store,
        ));

        let mut gui = gui::DatabaseCraftGui::new(store.clone(), rt.clone());

        assert_eq!(gui.canvas_root_table.as_deref(), Some("categories"));
        assert!(gui.canvas_spec.is_some());
        assert!(gui.canvas_relations.is_some());

        // Sprout products 1:N
        gui.sprout_relation("products", true);
        let sprouted_spec = gui.canvas_spec.as_ref().ok_or("missing canvas_spec")?;
        assert_eq!(sprouted_spec.nested_relations.len(), 1);
        assert_eq!(sprouted_spec.nested_relations[0].relation_name, "products");

        // Add inline rollup: SUM(products.price) as total_value
        gui.add_canvas_aggregation(
            Some("products".to_string()),
            "price".to_string(),
            AggFunc::Sum,
            "total_value".to_string(),
        );

        let res = gui.canvas_result.as_ref().ok_or("missing canvas_result")?;
        assert_eq!(res["success"], true);
        let data = res["result"]["data"].as_array().ok_or("missing data")?;
        assert_eq!(data.len(), 3);

        // Check Category 1: Audio Hardware has total_value $1148 and 2 products
        let cat1 = &data[0];
        assert_eq!(cat1["name"], "Audio Hardware");
        assert_eq!(cat1["total_value"], 1148.0);
        let cat1_products = cat1["products"].as_array().ok_or("missing products")?;
        assert_eq!(cat1_products.len(), 2);

        Ok(())
    }

    #[test]
    fn test_northwind_sprouted_perspective_and_density() -> Result<(), Box<dyn std::error::Error>> {
        use databasecraft_core::canvas::AggFunc;

        let store = Arc::new(DatabaseStore::open_in_memory()?);
        let rt = Arc::new(tokio::runtime::Runtime::new()?);

        // Seed Northwind commercial dataset
        rt.block_on(dispatch(
            Command::SeedDemo {
                name: "northwind".to_string(),
            },
            &store,
        ));

        let mut gui = gui::DatabaseCraftGui::new(store.clone(), rt.clone());
        gui.selected_table = Some("customers".to_string());
        gui.init_canvas_for_table("customers");

        assert_eq!(gui.canvas_root_table.as_deref(), Some("customers"));
        assert_eq!(gui.canvas_density, gui::CanvasDensity::Standard);

        // Test density switching
        gui.canvas_density = gui::CanvasDensity::Compact;
        assert_eq!(gui.canvas_density.row_height(), 22.0);

        // Sprout orders (1:N)
        gui.sprout_relation("orders", true);
        let spec = gui.canvas_spec.as_ref().ok_or("missing canvas_spec")?;
        assert_eq!(spec.nested_relations.len(), 1);
        assert_eq!(spec.nested_relations[0].relation_name, "orders");

        // Add inline rollup: SUM(orders.freight) as total_freight
        gui.add_canvas_aggregation(
            Some("orders".to_string()),
            "freight".to_string(),
            AggFunc::Sum,
            "total_freight".to_string(),
        );

        let res = gui.canvas_result.as_ref().ok_or("missing canvas_result")?;
        assert_eq!(res["success"], true);
        let data = res["result"]["data"].as_array().ok_or("missing data")?;
        assert_eq!(data.len(), 4); // 4 customers

        // Customer 1: Tokyo Traders has 2 orders and $50.50 freight
        let cust1 = &data[0];
        assert_eq!(cust1["company_name"], "Tokyo Traders");
        assert_eq!(cust1["city"], "Tokyo");
        assert_eq!(cust1["total_freight"], 50.5);

        let cust1_orders = cust1["orders"].as_array().ok_or("missing orders")?;
        assert_eq!(cust1_orders.len(), 2);
        assert_eq!(cust1_orders[0]["status"], "Delivered");
        assert_eq!(cust1_orders[1]["status"], "Shipped");

        Ok(())
    }

    #[test]
    fn test_alerts_and_watchdog_gui_integration() -> Result<(), Box<dyn std::error::Error>> {
        use databasecraft_core::notifications::NotificationCategory;

        let store = Arc::new(DatabaseStore::open_in_memory()?);
        let rt = Arc::new(tokio::runtime::Runtime::new()?);

        // Seed demo data
        rt.block_on(dispatch(
            Command::SeedDemo {
                name: "ecommerce".to_string(),
            },
            &store,
        ));

        // Create table employees (quiescent archetype)
        let create_emp =
            "CREATE TABLE IF NOT EXISTS employees (id INTEGER PRIMARY KEY, name TEXT);";
        rt.block_on(dispatch(
            Command::Query {
                sql: create_emp.to_string(),
            },
            &store,
        ));

        let mut gui = gui::DatabaseCraftGui::new(store.clone(), rt.clone());
        assert_eq!(gui.active_tab, gui::ActiveTab::Dashboard);
        assert!(gui.selected_cell.is_none());

        // Simulate high churn on quiescent employees table (> 10 mut/min)
        for i in 0..15 {
            let insert_sql = format!("INSERT INTO employees (name) VALUES ('Test-{i}');");
            rt.block_on(dispatch(Command::Query { sql: insert_sql }, &store));
            rt.block_on(dispatch(
                Command::WatchdogRecordMutation {
                    table: "employees".to_string(),
                },
                &store,
            ));
        }

        // Run watchdog scan via GUI method
        gui.run_watchdog_check();

        assert!(gui.watchdog_last_check.is_some());
        assert!(!gui.notifications.is_empty());
        assert!(gui.unread_alerts_count >= 1);

        // Verify QuiescenceAnomaly notification
        let anomaly = gui
            .notifications
            .iter()
            .find(|n| n.category == NotificationCategory::QuiescenceAnomaly)
            .ok_or("missing QuiescenceAnomaly notification")?;
        assert_eq!(anomaly.source_entity.as_deref(), Some("table:employees"));
        assert!(!anomaly.acknowledged);

        // Acknowledge notification
        let anomaly_id = anomaly.id.clone();
        gui.ack_notification(&anomaly_id);

        let acked_anomaly = gui
            .notifications
            .iter()
            .find(|n| n.id == anomaly_id)
            .ok_or("missing acked notification")?;
        assert!(acked_anomaly.acknowledged);

        // Switch active tab to Alerts
        gui.active_tab = gui::ActiveTab::Alerts;
        assert_eq!(gui.active_tab, gui::ActiveTab::Alerts);

        Ok(())
    }

    #[test]
    fn test_canvas_in_place_cell_edit_and_undo_stack() -> Result<(), Box<dyn std::error::Error>> {
        let store = Arc::new(DatabaseStore::open_in_memory()?);
        let rt = Arc::new(Runtime::new()?);

        // Seed Northwind dataset
        rt.block_on(dispatch(
            Command::SeedDemo {
                name: "northwind".to_string(),
            },
            &store,
        ));

        let mut gui = gui::DatabaseCraftGui::new(store.clone(), rt.clone());
        gui.selected_table = Some("customers".to_string());
        gui.init_canvas_for_table("customers");

        assert!(gui.canvas_result.is_some());

        // 1. Simulate in-place cell edit
        gui.active_cell_edit = Some(gui::ActiveCellEdit {
            table: "customers".to_string(),
            pk_col: "id".to_string(),
            pk_val: serde_json::json!(1),
            col: "company_name".to_string(),
            initial_str: "Tokyo Traders".to_string(),
            edit_str: "Tokyo Global Tech".to_string(),
        });

        gui.commit_cell_edit();
        assert_eq!(gui.cell_undo_stack.len(), 1);
        assert_eq!(gui.cell_redo_stack.len(), 0);

        // Verify database value changed
        let qr = store.query("SELECT company_name FROM customers WHERE id = 1;")?;
        assert_eq!(
            qr.rows.first().and_then(|r| r.first()),
            Some(&serde_json::Value::String("Tokyo Global Tech".to_string()))
        );

        // 2. Test Undo
        gui.undo_cell_mutation();
        assert_eq!(gui.cell_undo_stack.len(), 0);
        assert_eq!(gui.cell_redo_stack.len(), 1);

        let qr_undo = store.query("SELECT company_name FROM customers WHERE id = 1;")?;
        assert_eq!(
            qr_undo.rows.first().and_then(|r| r.first()),
            Some(&serde_json::Value::String("Tokyo Traders".to_string()))
        );

        // 3. Test Redo
        gui.redo_cell_mutation();
        assert_eq!(gui.cell_undo_stack.len(), 1);
        assert_eq!(gui.cell_redo_stack.len(), 0);

        let qr_redo = store.query("SELECT company_name FROM customers WHERE id = 1;")?;
        assert_eq!(
            qr_redo.rows.first().and_then(|r| r.first()),
            Some(&serde_json::Value::String("Tokyo Global Tech".to_string()))
        );

        // 4. Test Compact Joins / Foreign Key Inlining on orders table
        gui.selected_table = Some("orders".to_string());
        gui.init_canvas_for_table("orders");
        gui.inline_foreign_key("customers");

        let spec = gui.canvas_spec.as_ref().ok_or("missing canvas_spec")?;
        assert_eq!(spec.inlined_lookups.len(), 1);
        assert_eq!(spec.inlined_lookups[0].foreign_table, "customers");
        assert_eq!(spec.inlined_lookups[0].display_col, "company_name");

        let res = gui.canvas_result.as_ref().ok_or("missing canvas_result")?;
        assert_eq!(res["success"], true);

        // 5. Test Interactive Canvas Column Sorting
        gui.toggle_canvas_sort("order_date");
        let spec_sorted = gui.canvas_spec.as_ref().ok_or("missing canvas_spec")?;
        assert_eq!(spec_sorted.sort.len(), 1);
        assert_eq!(spec_sorted.sort[0].column, "order_date");
        assert!(!spec_sorted.sort[0].descending); // ASC

        gui.toggle_canvas_sort("order_date");
        let spec_desc = gui.canvas_spec.as_ref().ok_or("missing canvas_spec")?;
        assert!(spec_desc.sort[0].descending); // DESC

        gui.toggle_canvas_sort("order_date");
        let spec_none = gui.canvas_spec.as_ref().ok_or("missing canvas_spec")?;
        assert_eq!(spec_none.sort.len(), 0); // Removed

        Ok(())
    }

    #[test]
    fn test_canvas_interactive_column_resizing_and_reordering(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let store = Arc::new(DatabaseStore::open_in_memory()?);
        let rt = Arc::new(Runtime::new()?);

        // Seed ecommerce dataset
        rt.block_on(dispatch(
            Command::SeedDemo {
                name: "ecommerce".to_string(),
            },
            &store,
        ));

        let mut gui = gui::DatabaseCraftGui::new(store.clone(), rt.clone());
        assert_eq!(gui.canvas_root_table.as_deref(), Some("categories"));

        let initial_cols: Vec<String> = gui
            .canvas_spec
            .as_ref()
            .ok_or("missing canvas_spec")?
            .columns
            .iter()
            .map(|c| c.name.clone())
            .collect();
        assert_eq!(initial_cols, vec!["id", "name", "slug"]);

        // 1. Test Drag-and-Drop Reordering: move "slug" before "id"
        gui.reorder_canvas_column("slug", "id", false);

        let reordered_cols: Vec<String> = gui
            .canvas_spec
            .as_ref()
            .ok_or("missing canvas_spec")?
            .columns
            .iter()
            .map(|c| c.name.clone())
            .collect();
        assert_eq!(reordered_cols, vec!["slug", "id", "name"]);

        // Verify canvas query executed with reordered columns
        let res = gui.canvas_result.as_ref().ok_or("missing canvas_result")?;
        assert_eq!(res["success"], true);

        // 2. Test Column Resizing
        assert_eq!(gui.get_column_width("slug"), 135.0); // Standard density default
        gui.set_column_width("slug", 280.0);
        assert_eq!(gui.get_column_width("slug"), 280.0);

        // Check persistent AST width
        let slug_col = gui
            .canvas_spec
            .as_ref()
            .and_then(|s| s.columns.iter().find(|c| c.name == "slug"))
            .ok_or("missing slug column")?;
        assert_eq!(slug_col.width_px, Some(280));

        // 3. Test Inlined Lookup Width
        gui.set_column_width("customer_name", 220.0);
        assert_eq!(gui.get_column_width("customer_name"), 220.0);

        // 4. Test Reset Widths
        gui.canvas_column_widths.clear();
        assert_eq!(gui.get_column_width("customer_name"), 135.0);

        Ok(())
    }

    #[tokio::test]
    async fn test_control_channel_tcp_loopback() -> Result<(), Box<dyn std::error::Error>> {
        let store = Arc::new(DatabaseStore::open_in_memory()?);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let addr = listener.local_addr()?;

        let control_store = store.clone();
        tokio::spawn(async move {
            if let Ok((mut socket, _)) = listener.accept().await {
                use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
                let (reader, mut writer) = socket.split();
                let mut lines = BufReader::new(reader).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    let resp = if let Ok(req) = serde_json::from_str::<Value>(trimmed) {
                        let method = req["method"].as_str().unwrap_or("");
                        let id = req.get("id").cloned();
                        match method {
                            "initialize" => serde_json::json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": { "protocolVersion": negotiate_protocol(req.get("params")) }
                            }),
                            "tools/call" => {
                                let res = dispatch(Command::Status, &control_store).await;
                                serde_json::json!({
                                    "jsonrpc": "2.0",
                                    "id": id,
                                    "result": { "content": [{ "type": "text", "text": res.to_string() }] }
                                })
                            }
                            _ => {
                                serde_json::json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": "Method not found" } })
                            }
                        }
                    } else {
                        serde_json::json!({ "error": "invalid json" })
                    };
                    let _ = writer.write_all(format!("{resp}\n").as_bytes()).await;
                }
            }
        });

        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let mut stream = tokio::net::TcpStream::connect(addr).await?;
        let (reader, mut writer) = stream.split();
        let mut lines = BufReader::new(reader).lines();

        writer
            .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\"}\n")
            .await?;
        let line1 = lines
            .next_line()
            .await?
            .ok_or("no response to initialize")?;
        let resp1: Value = serde_json::from_str(&line1)?;
        assert_eq!(resp1["result"]["protocolVersion"], "2026-07-28");

        writer
            .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"db_status\"}}\n")
            .await?;
        let line2 = lines
            .next_line()
            .await?
            .ok_or("no response to tools/call")?;
        let resp2: Value = serde_json::from_str(&line2)?;
        assert_eq!(resp2["id"], 2);
        let text = resp2["result"]["content"][0]["text"].as_str().unwrap_or("");
        assert!(text.contains("databasecraft"));
        Ok(())
    }

    #[test]
    fn test_menu_bar_and_help_suite_integration() -> Result<(), Box<dyn std::error::Error>> {
        use crate::gui::{ActiveDialog, ActiveTab};
        let store = Arc::new(DatabaseStore::open_in_memory()?);
        let rt = Arc::new(tokio::runtime::Runtime::new()?);
        let mut app = gui::DatabaseCraftGui::new(store.clone(), rt.clone());

        // 1. Verify default menu bar workstation visibility flags
        assert!(app.show_nav_rail);
        assert!(app.show_top_command_bar);
        assert!(app.show_status_footer);
        // No invented entries: the recent list starts empty unless loaded from disk.
        assert!(app.recent_databases.is_empty());

        // 2. Test Help Suite dialog state transitions
        assert_eq!(app.active_dialog, None);

        // Command Palette
        app.active_dialog = Some(ActiveDialog::CommandPalette);
        app.command_palette_query = "canvas".to_string();
        assert_eq!(app.active_dialog, Some(ActiveDialog::CommandPalette));

        // Keyboard Shortcuts
        app.active_dialog = Some(ActiveDialog::KeyboardShortcuts);
        assert_eq!(app.active_dialog, Some(ActiveDialog::KeyboardShortcuts));

        // Project Docs (tabbed Help Center via the shared kit)
        app.help.open_tab(craft_biz_ui::help::HelpTab::Docs);
        assert!(app.help.is_open());

        // Licenses & Notices
        app.active_dialog = Some(ActiveDialog::LicensesNotices);
        assert_eq!(app.active_dialog, Some(ActiveDialog::LicensesNotices));

        // About
        app.active_dialog = Some(ActiveDialog::About);
        assert_eq!(app.active_dialog, Some(ActiveDialog::About));

        // Preferences
        app.active_dialog = Some(ActiveDialog::Preferences);
        assert_eq!(app.active_dialog, Some(ActiveDialog::Preferences));

        // Close dialog
        app.active_dialog = None;
        assert_eq!(app.active_dialog, None);

        // 3. Test toggle panel visibility
        app.show_nav_rail = false;
        app.show_top_command_bar = false;
        app.show_status_footer = false;
        assert!(!app.show_nav_rail);
        assert!(!app.show_top_command_bar);
        assert!(!app.show_status_footer);

        // 4. Test workspace switching
        app.active_tab = ActiveTab::Canvas;
        assert_eq!(app.active_tab, ActiveTab::Canvas);
        app.active_tab = ActiveTab::Alerts;
        assert_eq!(app.active_tab, ActiveTab::Alerts);

        Ok(())
    }

    #[test]
    fn test_canvas_phase_b_filters_and_visibility() -> Result<(), Box<dyn std::error::Error>> {
        use databasecraft_core::canvas::FilterOp;
        let store = Arc::new(DatabaseStore::open_in_memory()?);
        let rt = Arc::new(tokio::runtime::Runtime::new()?);

        rt.block_on(databasecraft_core::dispatch(
            databasecraft_core::Command::SeedDemo {
                name: "northwind".to_string(),
            },
            &store,
        ));

        let mut gui = gui::DatabaseCraftGui::new(store.clone(), rt.clone());
        gui.init_canvas_for_table("customers");
        gui.sprout_relation("orders", true);

        let initial_count = gui
            .canvas_result
            .as_ref()
            .and_then(|r| r["result"]["data"].as_array())
            .map(|a| a.len())
            .unwrap_or(0);
        assert!(initial_count >= 2, "Expected >= 2 customers");

        // 1. Add SQL filter chip (Eq) and verify filtered result count
        let first_company = gui
            .canvas_result
            .as_ref()
            .and_then(|r| r["result"]["data"].as_array())
            .and_then(|a| a.first())
            .and_then(|row| row.get("company_name"))
            .cloned()
            .unwrap_or(serde_json::Value::String("Alfreds".to_string()));

        gui.add_canvas_filter("company_name".to_string(), FilterOp::Eq, first_company);
        let filtered_count = gui
            .canvas_result
            .as_ref()
            .and_then(|r| r["result"]["data"].as_array())
            .map(|a| a.len())
            .unwrap_or(0);
        assert_eq!(filtered_count, 1);
        assert_eq!(gui.canvas_spec.as_ref().map(|s| s.filters.len()), Some(1));

        // 2. Remove filter chip and verify all rows return
        gui.remove_canvas_filter(0);
        let restored_count = gui
            .canvas_result
            .as_ref()
            .and_then(|r| r["result"]["data"].as_array())
            .map(|a| a.len())
            .unwrap_or(0);
        assert_eq!(restored_count, initial_count);

        // 3. Clear filters
        gui.add_canvas_filter(
            "company_name".to_string(),
            FilterOp::IsNotNull,
            serde_json::Value::Null,
        );
        gui.clear_canvas_filters();
        assert_eq!(gui.canvas_spec.as_ref().map(|s| s.filters.len()), Some(0));

        // 4. Column visibility toggles (root & nested)
        gui.set_column_visibility("country", false);
        assert_eq!(
            gui.canvas_spec
                .as_ref()
                .and_then(|s| s.columns.iter().find(|c| c.name == "country"))
                .map(|c| c.visible),
            Some(false)
        );
        let nested_col = gui
            .canvas_spec
            .as_ref()
            .and_then(|s| s.nested_relations.first())
            .and_then(|r| r.columns.first())
            .map(|c| c.name.clone())
            .ok_or("missing nested relation column")?;
        gui.set_nested_column_visibility("orders", &nested_col, false);
        assert_eq!(
            gui.canvas_spec
                .as_ref()
                .and_then(|s| s.nested_relations.first())
                .and_then(|r| r.columns.iter().find(|c| c.name == nested_col))
                .map(|c| c.visible),
            Some(false)
        );

        Ok(())
    }

    #[test]
    fn test_canvas_phase_c_algebra_history_and_persistence(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let store = Arc::new(DatabaseStore::open_in_memory()?);
        let rt = Arc::new(tokio::runtime::Runtime::new()?);

        rt.block_on(databasecraft_core::dispatch(
            databasecraft_core::Command::SeedDemo {
                name: "northwind".to_string(),
            },
            &store,
        ));

        let mut gui = gui::DatabaseCraftGui::new(store.clone(), rt.clone());
        gui.init_canvas_for_table("orders");

        // 1. Calculated formula column (fx)
        gui.add_canvas_formula("double_freight".to_string(), "freight * 2".to_string());
        let has_formula_val = gui
            .canvas_result
            .as_ref()
            .and_then(|r| r["result"]["data"].as_array())
            .and_then(|a| a.first())
            .and_then(|row| row.get("double_freight"))
            .and_then(|v| v.as_f64())
            .is_some();
        assert!(has_formula_val, "Expected calculated formula column value");

        // 2. Undoable perspective history
        assert_eq!(gui.perspective_undo_stack.len(), 1);
        gui.undo_perspective();
        assert_eq!(gui.canvas_spec.as_ref().map(|s| s.formulas.len()), Some(0));
        assert_eq!(gui.perspective_redo_stack.len(), 1);

        gui.redo_perspective();
        assert_eq!(gui.canvas_spec.as_ref().map(|s| s.formulas.len()), Some(1));

        // 3. Saved perspectives SQLite persistence
        gui.save_current_perspective("orders_with_fx");
        assert_eq!(gui.saved_perspectives.len(), 1);
        assert!(!store
            .list_tables()?
            .contains(&"_dbcraft_perspectives".to_string()));

        // Switch away, then load saved perspective back
        gui.init_canvas_for_table("customers");
        assert_eq!(gui.canvas_root_table.as_deref(), Some("customers"));

        gui.load_saved_perspective("orders_with_fx");
        assert_eq!(gui.canvas_root_table.as_deref(), Some("orders"));
        assert_eq!(gui.canvas_spec.as_ref().map(|s| s.formulas.len()), Some(1));

        // Delete saved perspective
        gui.delete_saved_perspective("orders_with_fx");
        assert!(gui.saved_perspectives.is_empty());

        Ok(())
    }

    #[test]
    fn test_canvas_phase_d_import_and_pagination() -> Result<(), Box<dyn std::error::Error>> {
        let store = Arc::new(DatabaseStore::open_in_memory()?);
        let rt = Arc::new(tokio::runtime::Runtime::new()?);

        // 1. Import CSV with inferred types
        let csv = "sku,title,price,stock\nA-1,Widget One,19.5,10\nA-2,Widget Two,25.0,5\nA-3,Widget Three,30.0,8\n";
        let csv_count = store.import_csv_str("widgets", csv)?;
        assert_eq!(csv_count, 3);

        // 2. Import JSON array of objects
        let json = r#"[{"name":"Alpha","score":95},{"name":"Beta","score":88}]"#;
        let json_count = store.import_json_str("metrics_json", json)?;
        assert_eq!(json_count, 2);

        // 3. Test virtualized pagination in Canvas
        let mut gui = gui::DatabaseCraftGui::new(store.clone(), rt.clone());
        gui.init_canvas_for_table("widgets");
        gui.set_canvas_page_size(2);
        let page1_len = gui
            .canvas_result
            .as_ref()
            .and_then(|r| r["result"]["data"].as_array())
            .map(|a| a.len())
            .unwrap_or(0);
        assert_eq!(page1_len, 2);

        gui.next_canvas_page();
        let page2_len = gui
            .canvas_result
            .as_ref()
            .and_then(|r| r["result"]["data"].as_array())
            .map(|a| a.len())
            .unwrap_or(0);
        assert_eq!(page2_len, 1);

        gui.prev_canvas_page();
        assert_eq!(gui.canvas_spec.as_ref().and_then(|s| s.offset), Some(0));

        Ok(())
    }

    fn temp_db_path(name: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("dbcraft-gui-{}-{nanos}-{name}", std::process::id()))
    }

    fn remove_db(p: &std::path::Path) {
        let _ = std::fs::remove_file(p);
        let _ = std::fs::remove_file(format!("{}-wal", p.display()));
        let _ = std::fs::remove_file(format!("{}-shm", p.display()));
    }

    /// File > Open must really switch the database: tables, canvas, recent list and
    /// the shared handle the control port reads. Before 2026-12-09 it only set a
    /// status message.
    #[test]
    fn test_open_database_file_switches_everything() -> Result<(), Box<dyn std::error::Error>> {
        let path = temp_db_path("inventory.sqlite");
        {
            let file_store = DatabaseStore::open(&path)?;
            file_store.execute(
                "CREATE TABLE widgets (id INTEGER PRIMARY KEY, name TEXT);
                 INSERT INTO widgets (name) VALUES ('sprocket'), ('gear');",
            )?;
        }

        let store = Arc::new(DatabaseStore::open_in_memory()?);
        let rt = Arc::new(tokio::runtime::Runtime::new()?);
        let shared: gui::SharedStore = Arc::new(std::sync::RwLock::new(store.clone()));
        let mut app =
            gui::DatabaseCraftGui::new(store, rt.clone()).with_shared_store(shared.clone());
        app.cell_undo_stack.clear();
        assert!(app.tables.is_empty());

        app.open_database_file(&path).map_err(|e| e.to_string())?;
        assert_eq!(app.tables, vec!["widgets".to_string()]);
        assert_eq!(app.selected_table.as_deref(), Some("widgets"));
        assert_eq!(app.canvas_root_table.as_deref(), Some("widgets"));
        assert_eq!(app.recent_databases.len(), 1);
        assert!(app.current_db_label.ends_with("inventory.sqlite"));

        // The control port's view of the database moved too.
        let control_view = shared.read().map_err(|e| e.to_string())?.clone();
        let status = rt.block_on(dispatch(Command::Status, &control_view));
        assert_eq!(status["tables"], serde_json::json!(["widgets"]));

        // New in-memory database resets back to empty.
        app.new_in_memory_database().map_err(|e| e.to_string())?;
        assert!(app.tables.is_empty());
        assert!(app.canvas_spec.is_none());
        assert!(app.cell_undo_stack.is_empty());
        drop(app);
        remove_db(&path);
        Ok(())
    }

    #[test]
    fn test_open_non_database_fails_and_keeps_current() -> Result<(), Box<dyn std::error::Error>> {
        let bogus = temp_db_path("notes.db");
        std::fs::write(
            &bogus,
            b"this is plain text, definitely not an sqlite file....",
        )?;

        let store = Arc::new(DatabaseStore::open_in_memory()?);
        let rt = Arc::new(tokio::runtime::Runtime::new()?);
        let mut app = gui::DatabaseCraftGui::new(store, rt);
        rt_seed(&mut app)?;
        let before = app.tables.clone();
        assert!(!before.is_empty());

        assert!(app.open_database_file(&bogus).is_err());
        assert!(app.open_database_file(&temp_db_path("missing.db")).is_err());
        assert_eq!(
            app.tables, before,
            "failed open must not drop the current database"
        );
        assert!(app.recent_databases.is_empty());
        drop(app);
        let _ = std::fs::remove_file(&bogus);
        Ok(())
    }

    fn rt_seed(app: &mut gui::DatabaseCraftGui) -> Result<(), Box<dyn std::error::Error>> {
        let res = app.runtime.block_on(dispatch(
            Command::SeedDemo {
                name: "ecommerce".to_string(),
            },
            &app.store,
        ));
        if res["success"] != true {
            return Err(format!("seed failed: {res}").into());
        }
        app.refresh_tables();
        Ok(())
    }

    /// Opening a foreign database must not convert it to WAL mode.
    #[test]
    fn test_open_existing_keeps_journal_mode() -> Result<(), Box<dyn std::error::Error>> {
        let path = temp_db_path("foreign.sqlite");
        {
            // Create a plain rollback-journal database like another app would.
            let s = DatabaseStore::open_in_memory()?;
            s.execute("CREATE TABLE t (x INTEGER);")?;
            s.backup_into(path.to_string_lossy().as_ref())?;
        }
        let opened = DatabaseStore::open_existing(&path)?;
        let mode = opened.query("PRAGMA journal_mode;")?;
        assert_eq!(mode.rows[0][0], serde_json::json!("delete"));
        drop(opened);
        remove_db(&path);
        Ok(())
    }

    /// The NLQ panel puts the generated SQL into the editor and says which engine
    /// produced it (keyword engine here, so the test needs no model).
    #[test]
    fn test_nlq_fills_editor_and_names_engine() -> Result<(), Box<dyn std::error::Error>> {
        let store = Arc::new(DatabaseStore::open_in_memory()?);
        let rt = Arc::new(tokio::runtime::Runtime::new()?);
        let mut app = gui::DatabaseCraftGui::new(store, rt);
        rt_seed(&mut app)?;
        app.nlq_engine = "keyword".to_string();
        app.nlq_prompt = "products with price > 100".to_string();
        app.sql_query.clear();
        app.run_nlq_blocking();
        assert!(app.sql_query.contains("products"), "{}", app.sql_query);
        assert!(
            app.status_message.contains("keyword matcher"),
            "{}",
            app.status_message
        );
        assert!(app.nlq_pending.is_none());
        let res = app.nlq_result.clone().ok_or("no nlq result")?;
        assert_eq!(res["engine"], "keyword");
        Ok(())
    }

    /// Dialog fields become a quoted key=value string; odd passwords survive.
    #[test]
    fn test_pg_connection_string_quoting() -> Result<(), Box<dyn std::error::Error>> {
        let store = Arc::new(DatabaseStore::open_in_memory()?);
        let rt = Arc::new(tokio::runtime::Runtime::new()?);
        let mut app = gui::DatabaseCraftGui::new(store, rt);
        app.pg_host = "db.local".to_string();
        app.pg_port = "5433".to_string();
        app.pg_database = "shop".to_string();
        app.pg_user = "admin".to_string();
        app.pg_password = "it's a \\ pass".to_string();
        assert_eq!(
            app.pg_connection_string(),
            "host='db.local' port='5433' dbname='shop' user='admin' connect_timeout=5 password='it\\'s a \\\\ pass'"
        );
        // A failed connect keeps the current database.
        rt_seed(&mut app)?;
        let before = app.tables.clone();
        assert!(app
            .connect_postgres("host='127.0.0.1' port='9' dbname='x' user='x' connect_timeout=2")
            .is_err());
        assert_eq!(app.tables, before);
        Ok(())
    }

    /// Live: DATABASECRAFT_TEST_PG_URL / DATABASECRAFT_TEST_DOLTGRES_URL (see
    /// crates/databasecraft-core/tests/postgres_tests.rs). Run with `-- --ignored`.
    #[test]
    #[ignore]
    fn test_gui_connects_to_postgres_and_doltgres() -> Result<(), Box<dyn std::error::Error>> {
        for (var, engine) in [
            ("DATABASECRAFT_TEST_PG_URL", "postgres"),
            ("DATABASECRAFT_TEST_DOLTGRES_URL", "doltgres"),
        ] {
            let url = std::env::var(var).map_err(|_| format!("{var} not set"))?;
            let store = Arc::new(DatabaseStore::open_in_memory()?);
            let rt = Arc::new(tokio::runtime::Runtime::new()?);
            let shared: gui::SharedStore = Arc::new(std::sync::RwLock::new(store.clone()));
            let mut app =
                gui::DatabaseCraftGui::new(store, rt.clone()).with_shared_store(shared.clone());
            app.connect_postgres(&url).map_err(|e| e.to_string())?;
            assert!(
                app.current_db_label.starts_with(engine),
                "{}",
                app.current_db_label
            );
            assert!(
                !app.current_db_label.contains(":admin@"),
                "{}",
                app.current_db_label
            );
            assert!(
                app.tables.iter().any(|t| t == "customers"),
                "{:?}",
                app.tables
            );
            assert!(
                app.canvas_spec.is_some(),
                "canvas should initialise on the first table"
            );
            let control_view = shared.read().map_err(|e| e.to_string())?.clone();
            let status = rt.block_on(dispatch(Command::Status, &control_view));
            assert_eq!(status["engine"]["engine"], engine, "{status}");
        }
        Ok(())
    }

    /// Save Copy As writes a real, openable database and refuses to overwrite.
    #[test]
    fn test_save_copy_as_roundtrip() -> Result<(), Box<dyn std::error::Error>> {
        let store = Arc::new(DatabaseStore::open_in_memory()?);
        let rt = Arc::new(tokio::runtime::Runtime::new()?);
        let mut app = gui::DatabaseCraftGui::new(store, rt);
        rt_seed(&mut app)?;
        let target = temp_db_path("copy.dbcraft");
        app.save_copy_as(&target).map_err(|e| e.to_string())?;
        assert!(
            app.save_copy_as(&target).is_err(),
            "must refuse to overwrite"
        );
        app.open_database_file(&target).map_err(|e| e.to_string())?;
        assert!(app.tables.iter().any(|t| t == "products"));
        drop(app);
        remove_db(&target);
        Ok(())
    }
}

#[cfg(test)]
mod bug098_negotiate_tests {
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
