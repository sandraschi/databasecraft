//! L2 DatabaseCraft CLI and MCP Stdio Server.
//!
//! Stdout is 100% pure JSON-RPC in MCP mode. All diagnostics go to stderr.
//! Both CLI subcommands and MCP tools dispatch identically through `databasecraft_core::dispatch`.
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::unimplemented)]
#![deny(clippy::todo)]

mod history_cli;

use clap::{Parser, Subcommand};
use databasecraft_core::tools::{
    call_tool, parse_target, resource_read, resources_list, skill_read_tool, tools_list,
};
use databasecraft_core::{
    command_registry, describe_command, dispatch, skills, Command, APP_NAME, APP_VERSION,
    CONTROL_PORT,
};
use databasecraft_store::DatabaseStore;
use history_cli::HistoryOp;
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::Path;
use tokio::runtime::Runtime;

#[derive(Parser)]
#[command(
    name = "databasecraft-cli",
    about = "Pure-Rust Relational Database engine for the ArtCraft suite (CLI-first, MCP over stdio)",
    version = APP_VERSION
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Show DatabaseCraft status, tables count, and registered control port
    Status {
        #[arg(long)]
        db: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Execute a SQL query and display or return JSON rows
    Query {
        #[arg(long)]
        sql: String,
        #[arg(long)]
        db: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Inspect database schema (all tables or a single table)
    #[command(alias = "schema")]
    SchemaInspect {
        #[arg(long)]
        table: Option<String>,
        #[arg(long)]
        db: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Insert a record from a JSON string into a table
    RecordInsert {
        #[arg(long)]
        table: String,
        #[arg(long)]
        record: String,
        #[arg(long)]
        db: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Insert many records into one table, all or none (one transaction)
    BatchInsert {
        #[arg(long)]
        table: String,
        /// JSON array of record objects, or @path to a file holding one
        #[arg(long)]
        records: String,
        #[arg(long)]
        db: Option<String>,
    },
    /// Run several SQL statements, all or none (one transaction)
    Transaction {
        /// JSON array of {"sql": "...", "params": [...]} objects, or @path to a file holding one
        #[arg(long)]
        statements: String,
        #[arg(long)]
        db: Option<String>,
    },
    /// Full-text search over existing tables (all, or one with --table)
    TextSearch {
        /// Words to find; a trailing * matches a prefix
        query: String,
        #[arg(long)]
        table: Option<String>,
        #[arg(long)]
        limit: Option<usize>,
        #[arg(long)]
        offset: Option<usize>,
        #[arg(long)]
        db: Option<String>,
    },
    /// Build, rebuild or drop (--drop) the FTS5 search index of an existing SQLite table
    TextIndex {
        #[arg(long)]
        table: String,
        /// Columns to index (default: every text column)
        #[arg(long, value_delimiter = ',')]
        columns: Option<Vec<String>>,
        #[arg(long)]
        drop: bool,
        #[arg(long)]
        db: Option<String>,
    },
    /// Version history of a Doltgres server (read-only), as JSON
    History {
        #[command(subcommand)]
        op: HistoryOp,
        /// postgres:// URL of the Doltgres server
        #[arg(long, global = true)]
        db: Option<String>,
    },
    /// Import a Microsoft Access file (.mdb / .accdb) into a new SQLite file; prints the report as JSON.
    /// A password is read from the environment variable DATABASECRAFT_ACCESS_PASSWORD.
    ImportAccess {
        file: String,
        /// SQLite / .dbcraft file to create; must not exist yet
        #[arg(long)]
        to: String,
    },
    /// Export relational query directly formatted for DesignCraft, DeckCraft, WordCraft, GridCraft, or PdfCraft
    ExportMerge {
        #[arg(long)]
        query: String,
        #[arg(long)]
        target: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        out: Option<String>,
        #[arg(long)]
        db: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Export a clean SQLite snapshot and Datasette metadata.json (datasette.io)
    ExportDatasette {
        #[arg(long)]
        out_dir: String,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        include_internal: bool,
        #[arg(long)]
        db: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Seed a deterministic demo dataset (ecommerce, film, kpi)
    SeedDemo {
        #[arg(long)]
        name: String,
        #[arg(long)]
        db: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Generate a deterministic hashed word vector from text (lexical, not a language model)
    Embed {
        text: String,
        #[arg(long, default_value = "128")]
        dimensions: usize,
        #[arg(long)]
        json: bool,
    },
    /// Text search: hashed word vectors plus FTS5 BM25, fused with RRF
    SemanticSearch {
        query: String,
        #[arg(long)]
        vector_table: String,
        #[arg(long)]
        fts_table: Option<String>,
        #[arg(long, default_value = "128")]
        dimensions: usize,
        #[arg(long, default_value = "10")]
        top_k: usize,
        #[arg(long)]
        db: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Translate English/natural language prompt into schema-aware SQL with safety fences
    Nlq {
        prompt: String,
        #[arg(long)]
        db: Option<String>,
        /// auto (local Ollama model, keyword fallback), llm or keyword
        #[arg(long)]
        engine: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Detect near-duplicate records in a text column by word-overlap similarity
    Dedupe {
        table: String,
        column: String,
        #[arg(long)]
        threshold: Option<f32>,
        #[arg(long)]
        db: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Inspect schema to recommend missing foreign key indexes, primary keys, and FTS5 virtual tables
    Advisor {
        #[arg(long)]
        db: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Generate realistic context-aware synthetic rows matching column types and foreign keys
    Synthetic {
        table: String,
        #[arg(long, default_value = "5")]
        count: usize,
        #[arg(long)]
        insert: bool,
        #[arg(long)]
        db: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Ingest and chunk markdown or text document into relational, vector, and FTS5 tables
    Ingest {
        title: String,
        content: String,
        #[arg(long)]
        tags: Vec<String>,
        #[arg(long)]
        db: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Profile table columns for cardinality, null ratios, min/max bounds, and distinct counts
    Profile {
        table: String,
        #[arg(long)]
        db: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Rebuild database file to reclaim unused space and defragment
    Vacuum {
        #[arg(long)]
        db: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Create atomic backup copy of active database into specified file path
    Backup {
        path: String,
        #[arg(long)]
        db: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Inspect B-tree pages and foreign key relationships to detect database damage or inconsistencies
    Diagnose {
        #[arg(long)]
        db: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Repair database: reindex B-trees, purge orphaned foreign keys, or salvage records to clean clone
    Repair {
        #[arg(long, default_value = "auto")]
        action: String,
        #[arg(long)]
        salvage_path: Option<String>,
        #[arg(long)]
        db: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Construct a turnkey domain database schema: small_business, club, surgery, or creative_agency
    Construct {
        blueprint: String,
        #[arg(long, default_value_t = true)]
        seed: bool,
        #[arg(long, default_value_t = true)]
        search: bool,
        #[arg(long)]
        db: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// List all available domain database constructor blueprints
    Blueprints {
        #[arg(long)]
        json: bool,
    },
    /// Inspect forward (N:1) and reverse (1:N) foreign-key relationships for a table
    SchemaRelations {
        #[arg(long)]
        table: String,
        #[arg(long)]
        db: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Execute a Relational Canvas perspective query from a JSON spec string
    CanvasQuery {
        #[arg(long)]
        spec: String,
        #[arg(long)]
        db: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Atomically update a single table cell by primary key
    UpdateCell {
        #[arg(long)]
        table: String,
        #[arg(long)]
        pk_col: String,
        #[arg(long)]
        pk_val: String,
        #[arg(long)]
        col: String,
        #[arg(long)]
        new_val: String,
        #[arg(long)]
        db: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// List operational health notifications, disk space warnings, and quiescence anomalies
    Notifications {
        #[arg(long)]
        unack: bool,
        #[arg(long)]
        json: bool,
    },
    /// Run CTO watchdog evaluation across database for quiescence churn and integrity anomalies
    Watchdog {
        #[arg(long)]
        db: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// List all registered commands in the Craft command bus (id, label, signature)
    #[command(name = "commands")]
    Registry {
        #[arg(long)]
        json: bool,
    },
    /// Inspect parameter signature and description for a specific command ID
    Describe {
        command_id: String,
        #[arg(long)]
        json: bool,
    },
    /// Bundled agent skills: list, read, or export `skills/<name>/SKILL.md`
    Skills {
        /// Read one skill body instead of listing (`databasecraft-workflow`)
        #[arg(long)]
        show: Option<String>,
        /// Export skill files to this directory (refuses to overwrite without --force)
        #[arg(long)]
        export_to: Option<std::path::PathBuf>,
        #[arg(long)]
        force: bool,
        #[arg(long)]
        json: bool,
    },
    /// Compare the schemas of two databases (file paths or postgres:// URLs): tables, columns, foreign keys, indexes
    Diff {
        #[arg(long)]
        db1: String,
        #[arg(long)]
        db2: String,
        #[arg(long)]
        json: bool,
    },
    /// Launch the MCP (Model Context Protocol 2026-07-28) stdio server (Plane 1 headless or Plane 2 --attach)
    Mcp {
        #[arg(long)]
        db: Option<String>,
        /// Attach live to a running DatabaseCraft GUI on control port (Plane 2)
        #[arg(long)]
        attach: Option<u16>,
    },
}

/// A cell value from the command line: `null` for no value, a quoted JSON string for exactly
/// that text, anything else as the column's own type.
fn cell_arg(store: &DatabaseStore, table: &str, col: &str, arg: &str) -> Value {
    if arg == "null" {
        return Value::Null;
    }
    match serde_json::from_str(arg) {
        Ok(Value::String(s)) => Value::String(s),
        _ => databasecraft_core::cell_text::typed_value(store, table, col, arg),
    }
}

/// Parse a JSON argument given inline or as `@path` to a file.
fn json_arg(arg: &str) -> Result<Value, String> {
    let text = match arg.strip_prefix('@') {
        Some(path) => std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?,
        None => arg.to_string(),
    };
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

/// `--db` accepts a SQLite / .dbcraft file path or a `postgres://` / `postgresql://` URL
/// (Postgres, Doltgres). A database that cannot be opened is a hard error: silently
/// falling back to an empty in-memory database made every later command "succeed"
/// against nothing.
fn open_store(db_path: Option<&str>) -> DatabaseStore {
    match db_path {
        Some(p) if p.starts_with("postgres://") || p.starts_with("postgresql://") => {
            match DatabaseStore::connect_postgres(p) {
                Ok(store) => store,
                Err(e) => {
                    eprintln!(
                        "[databasecraft] Could not connect to {}: {e}",
                        databasecraft_store::pg::redact(p)
                    );
                    std::process::exit(1);
                }
            }
        }
        Some(p) => match DatabaseStore::open(Path::new(p)) {
            Ok(store) => store,
            Err(e) => {
                eprintln!("[databasecraft] Failed to open database at '{p}': {e}");
                std::process::exit(1);
            }
        },
        None => DatabaseStore::open_in_memory().unwrap_or_else(|_| {
            eprintln!("[databasecraft] Fatal: could not initialize in-memory store.");
            std::process::exit(1);
        }),
    }
}

/// Windows gives the main thread 1 MB of stack; argument parsing plus all subcommands in
/// one function need more than that in debug builds.
fn main() {
    let cli = std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(run);
    if !matches!(cli.map(|t| t.join()), Ok(Ok(()))) {
        std::process::exit(101);
    }
}

fn run() {
    let cli = Cli::parse();
    let rt = match Runtime::new() {
        Ok(r) => r,
        Err(e) => {
            eprintln!("[databasecraft] Failed to start tokio runtime: {e}");
            std::process::exit(1);
        }
    };

    match cli.command {
        Commands::Status { db, json } => {
            let store = open_store(db.as_deref());
            let res = rt.block_on(dispatch(Command::Status, &store));
            if json {
                println!("{res}");
            } else {
                println!("DatabaseCraft v{APP_VERSION} (Control Port: {CONTROL_PORT})");
                println!("Status: ready");
                println!("Tables count: {}", res["tables_count"]);
                if let Some(tables) = res["tables"].as_array() {
                    for t in tables {
                        println!(" - {}", t.as_str().unwrap_or(""));
                    }
                }
            }
        }
        Commands::Query { sql, db, json } => {
            let store = open_store(db.as_deref());
            let res = rt.block_on(dispatch(Command::Query { sql }, &store));
            if json {
                println!("{res}");
            } else if res["success"] == true {
                println!("Rows: {}", res["row_count"]);
                println!("{res}");
            } else {
                eprintln!("Error: {}", res["error"]);
            }
        }
        Commands::SchemaInspect { table, db, json } => {
            let store = open_store(db.as_deref());
            let res = rt.block_on(dispatch(Command::SchemaInspect { table }, &store));
            if json {
                println!("{res}");
            } else {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&res).unwrap_or_else(|_| res.to_string())
                );
            }
        }
        Commands::RecordInsert {
            table,
            record,
            db,
            json: _,
        } => {
            let store = open_store(db.as_deref());
            let rec_val: Value = match serde_json::from_str(&record) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("Invalid record JSON: {e}");
                    return;
                }
            };
            let res = rt.block_on(dispatch(
                Command::RecordInsert {
                    table,
                    record: rec_val,
                },
                &store,
            ));
            println!("{res}");
        }
        Commands::BatchInsert { table, records, db } => {
            let args = match json_arg(&records) {
                Ok(v) => json!({ "table": table, "records": v }),
                Err(e) => {
                    eprintln!("Invalid --records: {e}");
                    std::process::exit(2);
                }
            };
            let store = open_store(db.as_deref());
            let res = databasecraft_core::tools::call_tool(&rt, &store, "db_batch_insert", &args);
            println!("{res}");
            if res["success"] != true {
                std::process::exit(1);
            }
        }
        Commands::TextSearch {
            query,
            table,
            limit,
            offset,
            db,
        } => {
            let store = open_store(db.as_deref());
            let res = rt.block_on(dispatch(
                Command::TextSearch {
                    query,
                    table,
                    limit,
                    offset,
                },
                &store,
            ));
            println!("{res}");
            if res["success"] != true {
                std::process::exit(1);
            }
        }
        Commands::TextIndex {
            table,
            columns,
            drop,
            db,
        } => {
            let store = open_store(db.as_deref());
            let res = rt.block_on(dispatch(
                Command::TextIndex {
                    table,
                    columns,
                    drop,
                },
                &store,
            ));
            println!("{res}");
            if res["success"] != true {
                std::process::exit(1);
            }
        }
        Commands::History { op, db } => {
            let query = match op.into_query() {
                Ok(q) => q,
                Err(e) => {
                    eprintln!("[databasecraft] {e}");
                    std::process::exit(2);
                }
            };
            let store = open_store(db.as_deref());
            let res = rt.block_on(dispatch(Command::History { query }, &store));
            println!("{res}");
            if res["success"] != true {
                std::process::exit(1);
            }
        }
        Commands::ImportAccess { file, to } => {
            let store = open_store(None);
            let res = rt.block_on(dispatch(
                Command::ImportAccess {
                    path: file,
                    target: to,
                    password: std::env::var("DATABASECRAFT_ACCESS_PASSWORD").ok(),
                },
                &store,
            ));
            println!("{res}");
            if res["success"] != true {
                std::process::exit(1);
            }
        }
        Commands::Transaction { statements, db } => {
            let args = match json_arg(&statements) {
                Ok(v) => json!({ "statements": v }),
                Err(e) => {
                    eprintln!("Invalid --statements: {e}");
                    std::process::exit(2);
                }
            };
            let store = open_store(db.as_deref());
            let res = databasecraft_core::tools::call_tool(&rt, &store, "db_transaction", &args);
            println!("{res}");
            if res["success"] != true {
                std::process::exit(1);
            }
        }
        Commands::ExportMerge {
            query,
            target,
            name,
            out,
            db,
            json: _,
        } => {
            let store = open_store(db.as_deref());
            let parsed = match parse_target(&target) {
                Some(t) => t,
                None => {
                    eprintln!("Unknown export target '{target}'. Valid targets: designcraft, deckcraft, wordcraft, gridcraft, pdfcraft");
                    return;
                }
            };
            let res = rt.block_on(dispatch(
                Command::ExportMerge {
                    query,
                    target: parsed,
                    name,
                },
                &store,
            ));
            if let Some(out_path) = out {
                let formatted =
                    serde_json::to_string_pretty(&res).unwrap_or_else(|_| "{}".to_string());
                if let Err(e) = std::fs::write(&out_path, formatted) {
                    eprintln!("Failed to write export to {out_path}: {e}");
                } else {
                    println!("Export written successfully to {out_path}");
                }
            } else {
                println!("{res}");
            }
        }
        Commands::ExportDatasette {
            out_dir,
            title,
            include_internal,
            db,
            json,
        } => {
            let store = open_store(db.as_deref());
            let res = rt.block_on(dispatch(
                Command::ExportDatasette {
                    output_dir: out_dir,
                    title,
                    include_internal: Some(include_internal),
                },
                &store,
            ));
            if json {
                println!("{res}");
            } else if res["success"].as_bool() == Some(true) {
                println!(
                    "Datasette bundle exported to: {}\nLaunch: {}",
                    res["output_dir"].as_str().unwrap_or(""),
                    res["launch_command"].as_str().unwrap_or("")
                );
            } else {
                println!("{res}");
            }
        }
        Commands::SeedDemo { name, db, json } => {
            let store = open_store(db.as_deref());
            let res = rt.block_on(dispatch(Command::SeedDemo { name }, &store));
            if json {
                println!("{res}");
            } else {
                println!("Seeded dataset: {}", res["seeded"]);
                println!("Tables now available: {}", res["tables"]);
            }
        }
        Commands::Embed {
            text,
            dimensions,
            json,
        } => {
            let store = DatabaseStore::open_in_memory().unwrap_or_else(|_| {
                eprintln!("Failed to open in-memory store");
                std::process::exit(1);
            });
            let res = rt.block_on(dispatch(
                Command::RagEmbed {
                    text,
                    dimensions: Some(dimensions),
                },
                &store,
            ));
            if json {
                println!("{res}");
            } else {
                println!("Text:       {}", res["text"]);
                println!("Dimensions: {}", res["dimensions"]);
                if let Some(arr) = res["vector"].as_array() {
                    let preview: Vec<String> = arr
                        .iter()
                        .take(5)
                        .map(|v| format!("{:.4}", v.as_f64().unwrap_or(0.0)))
                        .collect();
                    println!(
                        "Vector:     [{}, ...] (length: {})",
                        preview.join(", "),
                        arr.len()
                    );
                }
            }
        }
        Commands::SemanticSearch {
            query,
            vector_table,
            fts_table,
            dimensions,
            top_k,
            db,
            json,
        } => {
            let store = open_store(db.as_deref());
            let res = rt.block_on(dispatch(
                Command::RagAsk {
                    vector_table,
                    fts_table,
                    query,
                    dimensions: Some(dimensions),
                    top_k: Some(top_k),
                },
                &store,
            ));
            if json {
                println!("{res}");
            } else {
                println!("Semantic Search Query: {}", res["query"]);
                println!("Mode:  {}", res["mode"]);
                println!("Hits:  {}", res["count"]);
                if let Some(hits) = res["hits"].as_array() {
                    for (i, hit) in hits.iter().enumerate() {
                        println!(
                            "  #{}: ID={} | Score={:.4} | Meta={}",
                            i + 1,
                            hit["id"],
                            hit.get("rrf_score")
                                .or_else(|| hit.get("score"))
                                .and_then(|v| v.as_f64())
                                .unwrap_or(0.0),
                            hit["metadata"]
                        );
                    }
                }
            }
        }
        Commands::Nlq {
            prompt,
            db,
            engine,
            json,
        } => {
            let store = open_store(db.as_deref());
            let res = rt.block_on(dispatch(Command::AiNlToSql { prompt, engine }, &store));
            if json {
                println!("{res}");
            } else if res["success"] == true {
                println!("Synthesized SQL: {}", res["sql"]);
                println!("Explanation:    {}", res["explanation"]);
                println!("Target Table:   {}", res["target_table"]);
                println!("Read-only:      {}", res["read_only"]);
                if res["engine"] == "llm" {
                    println!(
                        "Engine:         local model {} (compiled by SQLite, not run)",
                        res["model"].as_str().unwrap_or("?")
                    );
                } else {
                    println!(
                        "Engine:         keyword matcher (match strength {:.1})",
                        res["confidence"].as_f64().unwrap_or(0.0)
                    );
                    if let Some(reason) = res["fallback_reason"].as_str() {
                        println!("Fallback:       {reason}");
                    }
                }
            } else {
                eprintln!("Error: {}", res["error"]);
            }
        }
        Commands::Dedupe {
            table,
            column,
            threshold,
            db,
            json,
        } => {
            let store = open_store(db.as_deref());
            let res = rt.block_on(dispatch(
                Command::AiSemanticDedupe {
                    table,
                    column,
                    threshold,
                },
                &store,
            ));
            if json {
                println!("{res}");
            } else if res["success"] == true {
                println!(
                    "Evaluated {} pairs, found {} duplicate clusters:",
                    res["pairs_evaluated"], res["duplicates_found"]
                );
                if let Some(clusters) = res["clusters"].as_array() {
                    for c in clusters {
                        println!(
                            "  - [{:.1}%] {}",
                            c["similarity"].as_f64().unwrap_or(0.0) * 100.0,
                            c["recommendation"]
                        );
                    }
                }
            } else {
                eprintln!("Error: {}", res["error"]);
            }
        }
        Commands::Advisor { db, json } => {
            let store = open_store(db.as_deref());
            let res = rt.block_on(dispatch(Command::AiSchemaAdvisor, &store));
            if json {
                println!("{res}");
            } else if res["success"] == true {
                println!(
                    "Schema Advisor Analysis ({} tables inspected, {} recommendations):",
                    res["total_tables"], res["issues_found"]
                );
                if let Some(recs) = res["recommendations"].as_array() {
                    for r in recs {
                        println!("  [{}] Table {}: {}", r["priority"], r["table"], r["issue"]);
                        println!("     -> {}", r["recommendation"]);
                        if let Some(ddl) = r["ddl_fix"].as_str() {
                            println!("     Fix: {ddl}");
                        }
                    }
                }
            } else {
                eprintln!("Error: {}", res["error"]);
            }
        }
        Commands::Synthetic {
            table,
            count,
            insert,
            db,
            json,
        } => {
            let store = open_store(db.as_deref());
            let res = rt.block_on(dispatch(
                Command::AiGenerateSynthetic {
                    table,
                    count,
                    insert: Some(insert),
                },
                &store,
            ));
            if json {
                println!("{res}");
            } else if res["success"] == true {
                println!(
                    "Generated {} synthetic records for '{}' (inserted: {}):",
                    res["requested_count"], res["table"], res["inserted"]
                );
                println!(
                    "{}",
                    serde_json::to_string_pretty(&res["records"]).unwrap_or_default()
                );
            } else {
                eprintln!("Error: {}", res["error"]);
            }
        }
        Commands::Ingest {
            title,
            content,
            tags,
            db,
            json,
        } => {
            let store = open_store(db.as_deref());
            let res = rt.block_on(dispatch(
                Command::AiIngestDocument {
                    title,
                    content,
                    tags: Some(tags),
                },
                &store,
            ));
            if json {
                println!("{res}");
            } else if res["success"] == true {
                println!(
                    "Ingested document '{}': {} chunks indexed into '{}', '{}', and '{}'",
                    res["document_title"],
                    res["chunks_indexed"],
                    res["target_table"],
                    res["vector_table"],
                    res["fts_table"]
                );
            } else {
                eprintln!("Error: {}", res["error"]);
            }
        }
        Commands::Profile { table, db, json } => {
            let store = open_store(db.as_deref());
            let res = rt.block_on(dispatch(Command::DataProfile { table }, &store));
            if json {
                println!("{res}");
            } else if res["success"] == true {
                let prof = &res["profile"];
                println!(
                    "Profile for table '{}' (total rows: {}):",
                    prof["table"], prof["total_rows"]
                );
                if let Some(cols) = prof["columns"].as_array() {
                    for c in cols {
                        println!("  - {:20} {:10} | Nulls: {:5} | Distinct: {:5} | Min: {:?} | Max: {:?}",
                            c["name"].as_str().unwrap_or(""),
                            c["data_type"].as_str().unwrap_or(""),
                            c["null_count"],
                            c["distinct_count"],
                            c["min_value"],
                            c["max_value"]
                        );
                    }
                }
            } else {
                eprintln!("Error: {}", res["error"]);
            }
        }
        Commands::Vacuum { db, json } => {
            let store = open_store(db.as_deref());
            let res = rt.block_on(dispatch(Command::Vacuum, &store));
            if json {
                println!("{res}");
            } else {
                println!("Vacuum status: {}", res["status"]);
            }
        }
        Commands::Backup { path, db, json } => {
            let store = open_store(db.as_deref());
            let res = rt.block_on(dispatch(Command::Backup { path }, &store));
            if json {
                println!("{res}");
            } else {
                println!("Backup completed to: {}", res["backup_path"]);
            }
        }
        Commands::Diagnose { db, json } => {
            let store = open_store(db.as_deref());
            let res = rt.block_on(dispatch(Command::Diagnose, &store));
            if json {
                println!("{res}");
            } else if res["success"] == true {
                let report = &res["report"];
                println!("Health Status:         [{}]", report["status"]);
                println!(
                    "Integrity (B-Tree):    {}",
                    if report["integrity_ok"] == true {
                        "PASS (ok)"
                    } else {
                        "FAIL (corrupt)"
                    }
                );
                println!(
                    "Foreign Key Violations: {}",
                    report["fk_violations"]
                        .as_array()
                        .map(|a| a.len())
                        .unwrap_or(0)
                );
                if let Some(errs) = report["integrity_errors"].as_array() {
                    for err in errs {
                        eprintln!("  ! Integrity Error: {}", err.as_str().unwrap_or(""));
                    }
                }
                if let Some(fks) = report["fk_violations"].as_array() {
                    for fk in fks {
                        println!(
                            "  ! Orphan Row: Table '{}' rowid {} -> '{}' (fkid {})",
                            fk["table"].as_str().unwrap_or(""),
                            fk["rowid"],
                            fk["target_table"].as_str().unwrap_or(""),
                            fk["fkid"]
                        );
                    }
                }
            } else {
                eprintln!("Error: {}", res["error"]);
            }
        }
        Commands::Repair {
            action,
            salvage_path,
            db,
            json,
        } => {
            let store = open_store(db.as_deref());
            let res = rt.block_on(dispatch(
                Command::Repair {
                    action,
                    salvage_path,
                },
                &store,
            ));
            if json {
                println!("{res}");
            } else if res["success"] == true {
                if res["report"]["final_health_status"] == "INCOMPLETE" {
                    println!("Repair Action Incomplete, see losses: {}", res["action"]);
                } else {
                    println!("Repair Action Succeeded: {}", res["action"]);
                }
                if !res["report"].is_null() {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&res["report"]).unwrap_or_default()
                    );
                } else {
                    println!("Status: {}", res["status"]);
                }
            } else {
                eprintln!("Repair Error: {}", res["error"]);
            }
        }
        Commands::Construct {
            blueprint,
            seed,
            search,
            db,
            json,
        } => {
            let store = open_store(db.as_deref());
            let res = rt.block_on(dispatch(
                Command::Construct {
                    blueprint,
                    seed_sample_data: Some(seed),
                    enable_search_indexes: Some(search),
                },
                &store,
            ));
            if json {
                println!("{res}");
            } else if res["success"] == true {
                let c = &res["construction"];
                println!(
                    "Successfully Constructed Blueprint: {} ({})",
                    c["blueprint_name"], c["blueprint_id"]
                );
                println!(
                    "Tables Created ({}):",
                    c["tables_created"].as_array().map(|a| a.len()).unwrap_or(0)
                );
                if let Some(tbls) = c["tables_created"].as_array() {
                    for t in tbls {
                        println!("  - {}", t.as_str().unwrap_or(""));
                    }
                }
                println!(
                    "Indexes Created ({}):",
                    c["indexes_created"]
                        .as_array()
                        .map(|a| a.len())
                        .unwrap_or(0)
                );
                println!("FTS Search Tables: {:?}", c["fts_tables_created"]);
                println!("Sample Records Seeded: {}", c["sample_records_seeded"]);
            } else {
                eprintln!("Construction Error: {}", res["error"]);
            }
        }
        Commands::Blueprints { json } => {
            let store = DatabaseStore::open_in_memory().unwrap_or_else(|_| {
                eprintln!("Failed to open in-memory store");
                std::process::exit(1);
            });
            let res = rt.block_on(dispatch(Command::ListBlueprints, &store));
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&res["blueprints"]).unwrap_or_default()
                );
            } else if let Some(bps) = res["blueprints"].as_array() {
                println!(
                    "Available Domain Database Blueprints ({} archetypes):",
                    bps.len()
                );
                for bp in bps {
                    println!("\n  [{}] {} ({})", bp["id"], bp["name"], bp["category"]);
                    println!("    {}", bp["description"]);
                    if let Some(tbls) = bp["tables"].as_array() {
                        let names: Vec<&str> = tbls.iter().filter_map(|v| v.as_str()).collect();
                        println!("    Tables: {}", names.join(", "));
                    }
                }
            }
        }
        Commands::SchemaRelations { table, db, json } => {
            let store = open_store(db.as_deref());
            let res = rt.block_on(dispatch(Command::SchemaRelations { table }, &store));
            if json {
                println!("{res}");
            } else if res["success"] == true {
                println!("Table: {}", res["table"].as_str().unwrap_or(""));
                println!("Forward Relations (N:1):");
                if let Some(fw) = res["forward_relations"].as_array() {
                    for r in fw {
                        println!(
                            "  - {} -> {}.{} (via {})",
                            r["label"], r["table"], r["target_col"], r["source_col"]
                        );
                    }
                }
                println!("Reverse Relations (1:N):");
                if let Some(rev) = res["reverse_relations"].as_array() {
                    for r in rev {
                        println!(
                            "  - {} <- {}.{} (via {})",
                            r["label"], r["table"], r["target_col"], r["source_col"]
                        );
                    }
                }
            } else {
                eprintln!("Error: {}", res["error"]);
            }
        }
        Commands::CanvasQuery { spec, db, json } => {
            let store = open_store(db.as_deref());
            match serde_json::from_str::<databasecraft_core::canvas::CanvasSpec>(&spec) {
                Ok(parsed_spec) => {
                    let res =
                        rt.block_on(dispatch(Command::CanvasQuery { spec: parsed_spec }, &store));
                    if json {
                        println!("{res}");
                    } else if res["success"] == true {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&res["result"]).unwrap_or_default()
                        );
                    } else {
                        eprintln!("Canvas Query Error: {}", res["error"]);
                    }
                }
                Err(e) => eprintln!("Failed to parse CanvasSpec JSON: {e}"),
            }
        }
        Commands::UpdateCell {
            table,
            pk_col,
            pk_val,
            col,
            new_val,
            db,
            json,
        } => {
            let store = open_store(db.as_deref());
            let parsed_pk = cell_arg(&store, &table, &pk_col, &pk_val);
            let parsed_new = cell_arg(&store, &table, &col, &new_val);
            let res = rt.block_on(dispatch(
                Command::UpdateCell {
                    table,
                    pk_col,
                    pk_val: parsed_pk,
                    col,
                    new_val: parsed_new,
                },
                &store,
            ));
            if json {
                println!("{res}");
            } else if res["success"] == true {
                println!(
                    "Cell updated successfully: {}.{} for row {}={} (rows affected: {})",
                    res["table"], res["col"], res["pk_col"], res["pk_val"], res["rows_affected"]
                );
            } else {
                eprintln!("Update Error: {}", res["error"]);
            }
        }
        Commands::Notifications { unack, json } => {
            let notifs =
                databasecraft_core::notifications::global_notification_bus().list(None, unack);
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&notifs).unwrap_or_else(|_| "[]".to_string())
                );
            } else {
                println!("Active Notifications & Alerts ({} total):", notifs.len());
                for n in notifs {
                    let status = if n.acknowledged { "[ACK]" } else { "[UNACK]" };
                    println!(
                        "  {:8} {:7} {} - {}",
                        format!("[{:?}]", n.severity),
                        status,
                        n.title,
                        n.message
                    );
                }
            }
        }
        Commands::Watchdog { db, json } => {
            let store = open_store(db.as_deref());
            let res = rt.block_on(dispatch(Command::WatchdogCheck, &store));
            if json {
                println!("{res}");
            } else if res["success"] == true {
                println!("CTO Watchdog Anomaly Evaluation:");
                println!("  New alerts emitted: {}", res["new_alerts_emitted"]);
                println!("  Total unacknowledged: {}", res["total_unacknowledged"]);
                if let Some(alerts) = res["alerts"].as_array() {
                    for a in alerts {
                        println!("  - [{}] {} ({})", a["severity"], a["title"], a["message"]);
                    }
                }
            } else {
                eprintln!("Watchdog Error: {}", res["error"]);
            }
        }
        Commands::Registry { json } => {
            let registry = command_registry();
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&registry).unwrap_or_else(|_| "[]".to_string())
                );
            } else {
                println!(
                    "DatabaseCraft Command Bus Registry ({} commands):",
                    registry.len()
                );
                for cmd in registry {
                    println!("  {:20} - {}", cmd.id, cmd.description);
                }
            }
        }
        Commands::Describe { command_id, json } => match describe_command(&command_id) {
            Some(desc) => {
                if json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&desc).unwrap_or_else(|_| "{}".to_string())
                    );
                } else {
                    println!("Command: {}", desc.id);
                    println!("Label:   {}", desc.label);
                    println!("Details: {}", desc.description);
                    println!("Params:  {}", desc.params);
                }
            }
            None => {
                eprintln!(
                    "Unknown command ID: '{command_id}'. Run 'databasecraft-cli commands' to list all commands."
                );
                std::process::exit(1);
            }
        },
        Commands::Skills {
            show,
            export_to,
            force,
            json,
        } => {
            if let Some(name) = show {
                match skills::skill_read(&name) {
                    Some(body) => {
                        if json {
                            println!("{}", json!({ "name": name, "body": body }));
                        } else {
                            println!("{body}");
                        }
                    }
                    None => {
                        eprintln!(
                            "Unknown skill '{name}'. Available: {}",
                            skills::skill_names().join(", ")
                        );
                        std::process::exit(1);
                    }
                }
                return;
            }
            if let Some(dir) = export_to {
                for skill in skills::SKILLS {
                    let folder = dir.join(skill.name);
                    let target = folder.join("SKILL.md");
                    if target.exists() && !force {
                        eprintln!("Refuses to overwrite {} without --force", target.display());
                        std::process::exit(1);
                    }
                    if let Err(e) = std::fs::create_dir_all(&folder)
                        .and_then(|()| std::fs::write(&target, skill.body))
                    {
                        eprintln!("Export failed for {}: {e}", skill.name);
                        std::process::exit(1);
                    }
                    println!("Wrote {}", target.display());
                }
                return;
            }
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&skill_read_tool(&json!({})))
                        .unwrap_or_else(|_| "{}".to_string())
                );
            } else {
                println!("Bundled skills:");
                for skill in skills::SKILLS {
                    println!("  {:24} - {}", skill.name, skill.description);
                }
            }
        }
        Commands::Diff { db1, db2, json } => {
            // Both sides read-only; a missing file is an error, never a new empty database.
            let res = match databasecraft_core::schema_diff::open_other(&db1) {
                Ok(store1) => rt.block_on(dispatch(
                    Command::SchemaDiff { other: db2.clone() },
                    &store1,
                )),
                Err(e) => json!({ "success": false, "error": e.to_string() }),
            };
            if json {
                println!("{res}");
            } else if res["success"] != true {
                eprintln!("Error: {}", res["error"].as_str().unwrap_or("?"));
            } else {
                let d = &res["diff"];
                let names = |v: &Value| -> String {
                    v.as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(|x| x.as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        })
                        .unwrap_or_default()
                };
                println!("Schema diff: {db1} (db1) vs {db2} (db2)");
                if res["identical"] == true {
                    println!("  Identical: {} tables match.", d["tables_same"]);
                } else {
                    println!("  {} tables match.", d["tables_same"]);
                    for (key, label) in [
                        ("tables_only_left", "Only in db1"),
                        ("tables_only_right", "Only in db2"),
                    ] {
                        let n = names(&d[key]);
                        if !n.is_empty() {
                            println!("  {label}: {n}");
                        }
                    }
                    for t in d["tables_changed"].as_array().into_iter().flatten() {
                        println!("  Table '{}':", t["table"].as_str().unwrap_or(""));
                        for (key, label) in [
                            ("columns_only_left", "columns only in db1"),
                            ("columns_only_right", "columns only in db2"),
                            ("foreign_keys_only_left", "foreign keys only in db1"),
                            ("foreign_keys_only_right", "foreign keys only in db2"),
                            ("indexes_only_left", "indexes only in db1"),
                            ("indexes_only_right", "indexes only in db2"),
                        ] {
                            let n = names(&t[key]);
                            if !n.is_empty() {
                                println!("    {label}: {n}");
                            }
                        }
                        for c in t["columns_changed"].as_array().into_iter().flatten() {
                            println!(
                                "    column {}: db1 {}, db2 {}",
                                c["column"].as_str().unwrap_or(""),
                                c["left"].as_str().unwrap_or(""),
                                c["right"].as_str().unwrap_or("")
                            );
                        }
                    }
                }
            }
        }
        Commands::Mcp { db, attach } => {
            if let Some(port) = attach {
                run_mcp_attach(port);
            } else {
                let store = open_store(db.as_deref());
                run_mcp_stdio(&rt, &store);
            }
        }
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

/// Hand-rolled MCP 2026-07-28 line-delimited stdio framing loop.
/// Stdio invariant: stdout is 100% JSON-RPC. Diagnostics go to stderr.
fn run_mcp_stdio(rt: &Runtime, store: &DatabaseStore) {
    eprintln!("[databasecraft-mcp] Starting MCP server stdio loop (MCP 2026-07-28)");
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();

    for line in stdin.lock().lines() {
        let text = match line {
            Ok(t) => t,
            Err(_) => break,
        };
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }

        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("[databasecraft-mcp] JSON parse error: {e}");
                continue;
            }
        };

        let method = req["method"].as_str().unwrap_or("");
        let id = req.get("id").cloned();

        let response = match method {
            "initialize" => {
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "protocolVersion": negotiate_protocol(req.get("params")),
                        "capabilities": {
                            "tools": { "listChanged": false },
                            "resources": { "listChanged": false }
                        },
                        "serverInfo": {
                            "name": APP_NAME,
                            "version": APP_VERSION
                        }
                    }
                })
            }
            "notifications/initialized" => {
                // Client acknowledgment notification: no response required
                continue;
            }
            "ping" => {
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {}
                })
            }
            "tools/list" => {
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "tools": tools_list()
                    }
                })
            }
            "resources/list" => {
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "resources": resources_list()
                    }
                })
            }
            "resources/read" => {
                let params = req.get("params").cloned().unwrap_or(Value::Null);
                let uri = params["uri"].as_str().unwrap_or("");
                match resource_read(uri) {
                    Some(contents) => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": { "contents": [contents] }
                    }),
                    None => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": {
                            "code": -32002,
                            "message": format!("Resource not found: {uri}")
                        }
                    }),
                }
            }
            "tools/call" => {
                let params = req.get("params").cloned().unwrap_or(Value::Null);
                let tool_name = params["name"].as_str().unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                let tool_res = call_tool(rt, store, tool_name, &args);

                let is_error = tool_res
                    .get("success")
                    .and_then(|v| v.as_bool())
                    .map(|s| !s)
                    .unwrap_or(false);

                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "content": [
                            {
                                "type": "text",
                                "text": tool_res.to_string()
                            }
                        ],
                        "isError": is_error
                    }
                })
            }
            _ => {
                if id.is_some() {
                    json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": {
                            "code": -32601,
                            "message": format!("Method not found: {method}")
                        }
                    })
                } else {
                    continue;
                }
            }
        };

        let json_line = response.to_string();
        if let Err(e) = writeln!(stdout, "{json_line}") {
            eprintln!("[databasecraft-mcp] stdout write error: {e}");
            break;
        }
        let _ = stdout.flush();
    }
}

/// Attach over TCP to a live DatabaseCraft GUI on control port (Plane 2).
/// Relays MCP stdio to/from the live app's control socket.
fn run_mcp_attach(port: u16) {
    eprintln!(
        "[databasecraft-mcp] Attaching live to DatabaseCraft on control port {port} (Plane 2)..."
    );
    let mut tcp_stream = match std::net::TcpStream::connect(("127.0.0.1", port)) {
        Ok(s) => s,
        Err(e) => {
            eprintln!(
                "[databasecraft-mcp] Failed to connect to control port {port}: {e}. Ensure databasecraft.exe --control {port} is running."
            );
            std::process::exit(1);
        }
    };

    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    let mut tcp_reader = std::io::BufReader::new(match tcp_stream.try_clone() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("[databasecraft-mcp] Socket clone error: {e}");
            std::process::exit(1);
        }
    });

    // The window wrote its token to this user's settings folder; show that we can read it.
    let token = databasecraft_core::control_auth::token_file(port)
        .and_then(|f| std::fs::read_to_string(f).ok())
        .unwrap_or_default();
    let mut answer = String::new();
    let _ = writeln!(
        tcp_stream,
        "{}",
        databasecraft_core::control_auth::hello(&token)
    );
    let _ = tcp_reader.read_line(&mut answer);
    let accepted = serde_json::from_str::<Value>(&answer).is_ok_and(|v| v["auth"] == "ok");
    if !accepted {
        eprintln!(
            "[databasecraft-mcp] The window on port {port} did not accept the token of this user."
        );
        std::process::exit(1);
    }
    eprintln!("[databasecraft-mcp] Attached to live control channel. Relaying MCP stdio.");

    for line in stdin.lock().lines() {
        let text = match line {
            Ok(t) => t,
            Err(_) => break,
        };
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }

        if let Err(e) = writeln!(tcp_stream, "{trimmed}") {
            eprintln!("[databasecraft-mcp] Failed to send to control port: {e}");
            break;
        }
        let _ = tcp_stream.flush();

        let mut response_line = String::new();
        if let Err(e) = tcp_reader.read_line(&mut response_line) {
            eprintln!("[databasecraft-mcp] Failed to read from control port: {e}");
            break;
        }
        if let Err(e) = write!(stdout, "{response_line}") {
            eprintln!("[databasecraft-mcp] stdout write error: {e}");
            break;
        }
        let _ = stdout.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Without this the programs need VCRUNTIME140.dll, which a fresh Windows lacks.
    #[test]
    #[cfg(all(windows, target_env = "msvc"))]
    fn the_c_runtime_is_built_in() {
        let linked_in = std::hint::black_box(cfg!(target_feature = "crt-static"));
        assert!(linked_in, "see .cargo/config.toml");
    }

    #[test]
    fn a_cell_value_from_the_command_line_follows_the_column() -> Result<(), String> {
        let store = DatabaseStore::open_in_memory().map_err(|e| e.to_string())?;
        store
            .execute("CREATE TABLE t (code TEXT, n INTEGER); INSERT INTO t VALUES ('a', 1);")
            .map_err(|e| e.to_string())?;
        assert_eq!(cell_arg(&store, "t", "code", "007"), json!("007"));
        assert_eq!(cell_arg(&store, "t", "code", "42"), json!("42"));
        // A number column stores a number.
        let new = cell_arg(&store, "t", "n", "42");
        store
            .replace_cell("t", "code", &json!("a"), "n", &new)
            .map_err(|e| e.to_string())?;
        let stored = store
            .query("SELECT n, typeof(n) FROM t")
            .map_err(|e| e.to_string())?;
        assert_eq!(json!(stored.rows), json!([[42, "integer"]]));
        assert_eq!(cell_arg(&store, "t", "code", "null"), Value::Null);
        assert_eq!(cell_arg(&store, "t", "code", "\"null\""), json!("null"));
        Ok(())
    }

    fn tool_names() -> Vec<String> {
        tools_list()
            .as_array()
            .expect("tools_list is an array")
            .iter()
            .filter_map(|t| t["name"].as_str().map(str::to_string))
            .collect()
    }

    #[test]
    fn skill_tool_refs_exist_in_tools_list() {
        let names = tool_names();
        let mut refs = std::collections::HashSet::new();
        for skill in skills::SKILLS {
            let mut rest = skill.body;
            while let Some(start) = rest.find('`') {
                rest = &rest[start + 1..];
                let Some(end) = rest.find('`') else {
                    break;
                };
                let token = &rest[..end];
                if (token.starts_with("db_") || token.starts_with("canvas_"))
                    && token.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    refs.insert(token.to_string());
                }
                rest = &rest[end + 1..];
            }
        }
        assert!(!refs.is_empty(), "skill names at least one tool");
        for r in &refs {
            assert!(names.contains(r), "skill references unknown tool {r}");
        }
    }

    #[test]
    fn skill_read_tool_lists_and_reads() {
        let listed = skill_read_tool(&json!({}));
        assert_eq!(listed["success"], true);
        assert!(!listed["skills"]
            .as_array()
            .expect("skills array")
            .is_empty());
        let body = skill_read_tool(&json!({ "name": "databasecraft-workflow" }));
        assert_eq!(body["success"], true);
        assert!(body["body"]
            .as_str()
            .expect("body text")
            .contains("db_status"));
        let missing = skill_read_tool(&json!({ "name": "nope" }));
        assert_eq!(missing["success"], false);
    }

    #[test]
    fn resources_roundtrip() {
        let list = resources_list();
        let arr = list.as_array().expect("resources array");
        assert_eq!(arr.len(), skills::SKILLS.len());
        let uri = arr[0]["uri"].as_str().expect("resource uri");
        let read = resource_read(uri).expect("known uri reads");
        assert_eq!(read["mimeType"], "text/markdown");
        assert!(resource_read("skill://nope/SKILL.md").is_none());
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
