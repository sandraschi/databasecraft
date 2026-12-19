//! L2 DatabaseCraft CLI and MCP Stdio Server.
//!
//! Stdout is 100% pure JSON-RPC in MCP mode. All diagnostics go to stderr.
//! Both CLI subcommands and MCP tools dispatch identically through `databasecraft_core::dispatch`.
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::unimplemented)]
#![deny(clippy::todo)]

use clap::{Parser, Subcommand};
use databasecraft_core::{
    command_registry, describe_command, dispatch, models::ExportTarget, skills, Command, APP_NAME,
    APP_VERSION, CONTROL_PORT,
};
use databasecraft_store::DatabaseStore;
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
    /// Compare schemas between two databases (db1 vs db2) and report added/removed tables and columns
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

fn parse_target(s: &str) -> Option<ExportTarget> {
    match s.to_ascii_lowercase().as_str() {
        "design" | "designcraft" => Some(ExportTarget::DesignCraft),
        "deck" | "deckcraft" => Some(ExportTarget::DeckCraft),
        "word" | "wordcraft" => Some(ExportTarget::WordCraft),
        "grid" | "gridcraft" => Some(ExportTarget::GridCraft),
        "pdf" | "pdfcraft" => Some(ExportTarget::PdfCraft),
        _ => None,
    }
}

fn main() {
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
                println!("Repair Action Succeeded: {}", res["action"]);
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
            let parsed_pk: Value = serde_json::from_str(&pk_val).unwrap_or(Value::String(pk_val));
            let parsed_new: Value =
                serde_json::from_str(&new_val).unwrap_or(Value::String(new_val));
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
            let store1 = open_store(Some(&db1));
            let store2 = open_store(Some(&db2));
            let schema1 = match store1.inspect_all() {
                Ok(s) => s,
                Err(e) => {
                    let err = json!({ "success": false, "error": format!("Failed to inspect {db1}: {e}") });
                    if json {
                        println!("{err}");
                    } else {
                        eprintln!("{err}");
                    }
                    std::process::exit(1);
                }
            };
            let schema2 = match store2.inspect_all() {
                Ok(s) => s,
                Err(e) => {
                    let err = json!({ "success": false, "error": format!("Failed to inspect {db2}: {e}") });
                    if json {
                        println!("{err}");
                    } else {
                        eprintln!("{err}");
                    }
                    std::process::exit(1);
                }
            };

            let tables1: std::collections::HashMap<String, &databasecraft_store::TableSchema> =
                schema1.tables.iter().map(|t| (t.name.clone(), t)).collect();
            let tables2: std::collections::HashMap<String, &databasecraft_store::TableSchema> =
                schema2.tables.iter().map(|t| (t.name.clone(), t)).collect();

            let mut tables_added: Vec<String> = Vec::new();
            let mut tables_removed: Vec<String> = Vec::new();
            let mut tables_modified: Vec<Value> = Vec::new();

            for (name, t2) in &tables2 {
                match tables1.get(name) {
                    None => tables_added.push(name.clone()),
                    Some(t1) => {
                        let cols1: std::collections::HashMap<
                            String,
                            &databasecraft_store::ColumnInfo,
                        > = t1.columns.iter().map(|c| (c.name.clone(), c)).collect();
                        let cols2: std::collections::HashMap<
                            String,
                            &databasecraft_store::ColumnInfo,
                        > = t2.columns.iter().map(|c| (c.name.clone(), c)).collect();

                        let mut cols_added = Vec::new();
                        let mut cols_removed = Vec::new();
                        let mut cols_changed = Vec::new();

                        for (cname, c2) in &cols2 {
                            match cols1.get(cname) {
                                None => cols_added.push(cname.clone()),
                                Some(c1) => {
                                    if c1.data_type != c2.data_type {
                                        cols_changed.push(json!({
                                            "column": cname,
                                            "from": c1.data_type,
                                            "to": c2.data_type,
                                        }));
                                    }
                                }
                            }
                        }
                        for cname in cols1.keys() {
                            if !cols2.contains_key(cname) {
                                cols_removed.push(cname.clone());
                            }
                        }

                        if !cols_added.is_empty()
                            || !cols_removed.is_empty()
                            || !cols_changed.is_empty()
                        {
                            tables_modified.push(json!({
                                "table": name,
                                "columns_added": cols_added,
                                "columns_removed": cols_removed,
                                "columns_changed": cols_changed,
                            }));
                        }
                    }
                }
            }

            for name in tables1.keys() {
                if !tables2.contains_key(name) {
                    tables_removed.push(name.clone());
                }
            }

            tables_added.sort();
            tables_removed.sort();

            let identical =
                tables_added.is_empty() && tables_removed.is_empty() && tables_modified.is_empty();
            let res = json!({
                "success": true,
                "db1": db1,
                "db2": db2,
                "identical": identical,
                "tables_added": tables_added,
                "tables_removed": tables_removed,
                "tables_modified": tables_modified,
            });

            if json {
                println!("{res}");
            } else {
                println!("Database Schema Diff:");
                println!("  Database 1: {db1}");
                println!("  Database 2: {db2}");
                if identical {
                    println!("  Status: Identical schemas.");
                } else {
                    println!("  Status: Schemas differ.");
                    if !tables_added.is_empty() {
                        println!("  Tables added in db2: {}", tables_added.join(", "));
                    }
                    if !tables_removed.is_empty() {
                        println!("  Tables removed in db2: {}", tables_removed.join(", "));
                    }
                    for m in &tables_modified {
                        println!(
                            "  Table '{}' modifications: {m}",
                            m["table"].as_str().unwrap_or("")
                        );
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

pub fn tools_list() -> Value {
    json!([
        {
            "name": "db_status",
            "description": "Get DatabaseCraft status, table count, and registered control port 14113",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        },
        {
            "name": "db_query",
            "description": "Execute a SQL query against the DatabaseCraft store and retrieve structured records",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sql": { "type": "string", "description": "SQL statement (SELECT, INSERT, UPDATE, etc.)" }
                },
                "required": ["sql"]
            }
        },
        {
            "name": "db_schema_inspect",
            "description": "Inspect database schema, foreign keys, and column definitions across all tables or a specific table",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "table": { "type": "string", "description": "Optional table name. Omit to inspect entire database schema" }
                }
            }
        },
        {
            "name": "db_record_insert",
            "description": "Insert a structured JSON record into a table",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "table": { "type": "string", "description": "Target table name" },
                    "record": { "type": "object", "description": "Key-value mapping of column values" }
                },
                "required": ["table", "record"]
            }
        },
        {
            "name": "db_export_merge",
            "description": "Query database and format rows for another Craft family member (designcraft, deckcraft, wordcraft, gridcraft, pdfcraft)",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "SQL query producing records to format" },
                    "target": { "type": "string", "description": "Target craft: designcraft, deckcraft, wordcraft, gridcraft, or pdfcraft" },
                    "name": { "type": "string", "description": "Dataset or document title identifier" }
                },
                "required": ["query", "target"]
            }
        },
        {
            "name": "db_export_datasette",
            "description": "Export a clean SQLite snapshot and Datasette (datasette.io) metadata.json with table metadata and canned queries from saved perspectives",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "output_dir": { "type": "string", "description": "Directory where the .sqlite snapshot and metadata.json will be written" },
                    "title": { "type": "string", "description": "Optional Datasette display title (also used as database filename stem)" },
                    "include_internal": { "type": "boolean", "description": "Include _dbcraft_* internal metadata tables in the exported SQLite file (default false)" }
                },
                "required": ["output_dir"]
            }
        },
        {
            "name": "db_seed_demo",
            "description": "Seed deterministic demo dataset (ecommerce, film, kpi) for testing multi-app flows",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "Demo dataset name: ecommerce, film, or kpi" }
                },
                "required": ["name"]
            }
        },
        {
            "name": "db_vector_search",
            "description": "Nearest-neighbor search (cosine, dot_product, l2) over a stored vector table",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "table": { "type": "string", "description": "Vector table name" },
                    "vector": { "type": "array", "items": { "type": "number" }, "description": "Dense query vector" },
                    "metric": { "type": "string", "description": "Distance metric: cosine (default), dot_product, or l2" },
                    "top_k": { "type": "integer", "description": "Maximum number of results to return (default: 10)" }
                },
                "required": ["table", "vector"]
            }
        },
        {
            "name": "db_hybrid_search",
            "description": "Hybrid search combining stored vectors and FTS5 BM25 keywords with Reciprocal Rank Fusion",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "vector_table": { "type": "string", "description": "Dense vector table name" },
                    "fts_table": { "type": "string", "description": "SQLite FTS5 full-text table name" },
                    "query_text": { "type": "string", "description": "Natural language or keyword query string" },
                    "query_vector": { "type": "array", "items": { "type": "number" }, "description": "Dense query vector" },
                    "top_k": { "type": "integer", "description": "Maximum number of fused results to return (default: 10)" }
                },
                "required": ["vector_table", "fts_table", "query_text", "query_vector"]
            }
        },
        {
            "name": "db_rag_embed",
            "description": "Generate a deterministic hashed word vector from text (lexical, not a language-model embedding)",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "text": { "type": "string", "description": "Text to embed" },
                    "dimensions": { "type": "integer", "description": "Vector dimensionality (default: 128)" }
                },
                "required": ["text"]
            }
        },
        {
            "name": "db_semantic_search",
            "description": "Execute end-to-end semantic search using natural language text query (in-process embedding + hybrid RRF or vector search)",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "vector_table": { "type": "string", "description": "Dense vector table name" },
                    "fts_table": { "type": "string", "description": "Optional FTS5 table name for hybrid search" },
                    "query": { "type": "string", "description": "Natural language query text" },
                    "dimensions": { "type": "integer", "description": "Vector dimensionality (default: 128)" },
                    "top_k": { "type": "integer", "description": "Maximum number of results to return (default: 10)" }
                },
                "required": ["vector_table", "query"]
            }
        },
        {
            "name": "db_nlq",
            "description": "Translate a natural-language question into one SQLite statement for the open database. Uses a local Ollama model when available (SQL compiled by SQLite, not executed), otherwise a keyword matcher; the result says which engine answered and whether the SQL writes data.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "prompt": { "type": "string", "description": "Question, e.g. 'which customers ordered more than 3 times last year'" },
                    "engine": { "type": "string", "enum": ["auto", "llm", "keyword"], "description": "auto (default): local model with keyword fallback" }
                },
                "required": ["prompt"]
            }
        },
        {
            "name": "db_semantic_dedupe",
            "description": "Find near-duplicate records in a text column by word-overlap similarity (hashed word vectors)",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "table": { "type": "string", "description": "Table to analyze" },
                    "column": { "type": "string", "description": "Text column to embed and compare" },
                    "threshold": { "type": "number", "description": "Cosine similarity cutoff (default: 0.75)" }
                },
                "required": ["table", "column"]
            }
        },
        {
            "name": "db_schema_advisor",
            "description": "Inspect database schema for missing foreign key indexes, missing primary keys, and FTS5 candidates",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        },
        {
            "name": "db_generate_synthetic",
            "description": "Generate realistic domain-specific synthetic rows matching column types and foreign key references",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "table": { "type": "string", "description": "Target table name" },
                    "count": { "type": "integer", "description": "Number of rows to generate (default: 5)" },
                    "insert": { "type": "boolean", "description": "Whether to insert directly into table (default: false)" }
                },
                "required": ["table"]
            }
        },
        {
            "name": "db_ingest_document",
            "description": "Chunk unstructured markdown/text into sections and ingest into relational, vector, and FTS5 tables",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "title": { "type": "string", "description": "Document title" },
                    "content": { "type": "string", "description": "Markdown or plain text body" },
                    "tags": { "type": "array", "items": { "type": "string" }, "description": "Optional taxonomy tags" }
                },
                "required": ["title", "content"]
            }
        },
        {
            "name": "db_data_profile",
            "description": "Profile table columns for distinct cardinality, null ratios, min/max values, and data types",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "table": { "type": "string", "description": "Table name to profile" }
                },
                "required": ["table"]
            }
        },
        {
            "name": "db_vacuum",
            "description": "Defragment and reclaim unused disk space in database",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        },
        {
            "name": "db_backup",
            "description": "Create atomic online backup file of current database",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Target file path for backup (.dbcraft or .sqlite)" }
                },
                "required": ["path"]
            }
        },
        {
            "name": "db_diagnose",
            "description": "Inspect B-tree pages and foreign key relationships to detect database damage or inconsistencies",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        },
        {
            "name": "db_repair",
            "description": "Repair database: reindex B-trees, purge orphaned foreign keys, or salvage records to clean clone",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "description": "Repair action: auto (default), reindex, purge_orphans, or salvage" },
                    "salvage_path": { "type": "string", "description": "Target path when using salvage action" }
                }
            }
        },
        {
            "name": "db_construct",
            "description": "Construct a turnkey domain database schema: small_business, club, surgery, or creative_agency",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "blueprint": { "type": "string", "description": "Blueprint archetype: small_business, club, surgery, or creative_agency" },
                    "seed": { "type": "boolean", "description": "Whether to seed domain sample records (default: true)" },
                    "search": { "type": "boolean", "description": "Whether to create FTS5 and vector search indexes (default: true)" }
                },
                "required": ["blueprint"]
            }
        },
        {
            "name": "db_list_blueprints",
            "description": "List all turnkey domain database blueprints available for instant construction",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        },
        {
            "name": "canvas_query",
            "description": "Execute a hierarchical Relational Canvas perspective query with nested subqueries and rollups (Ultorg-style Non-1NF)",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "spec": { "type": "object", "description": "CanvasSpec JSON specifying root_table, columns, nested_relations, and aggregations" }
                },
                "required": ["spec"]
            }
        },
        {
            "name": "canvas_compile",
            "description": "Compile a Relational Canvas perspective specification into ANSI/SQLite JSON SQL without executing",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "spec": { "type": "object", "description": "CanvasSpec JSON object" }
                },
                "required": ["spec"]
            }
        },
        {
            "name": "db_schema_relations",
            "description": "Inspect forward (N:1) and reverse (1:N) foreign-key relationships for a table to discover suggested joins and compact joins",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "table": { "type": "string", "description": "Table name to discover relations for" }
                },
                "required": ["table"]
            }
        },
        {
            "name": "db_notifications_list",
            "description": "List operational health notifications, disk space warnings, and quiescence anomalies",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "severity": { "type": "string", "description": "Optional minimum severity: info, warning, critical, disaster" },
                    "unacknowledged_only": { "type": "boolean", "description": "Whether to return only unacknowledged alerts (default true)" }
                }
            }
        },
        {
            "name": "db_notification_ack",
            "description": "Acknowledge an operational alert or notification by ID",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Notification ID to acknowledge" }
                },
                "required": ["id"]
            }
        },
        {
            "name": "db_watchdog_check",
            "description": "Run CTO watchdog anomaly evaluation across database (evaluates quiescence violations, integrity, disk)",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        },
        {
            "name": "db_update_cell",
            "description": "Atomically update a single table cell identified by its primary key with validation, mutation tracking, and notification bus event",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "table": { "type": "string", "description": "Database table name" },
                    "pk_col": { "type": "string", "description": "Primary key column name (e.g. id)" },
                    "pk_val": { "description": "Primary key value of the row to update" },
                    "col": { "type": "string", "description": "Target column name to update" },
                    "new_val": { "description": "New value to write to the cell" }
                },
                "required": ["table", "pk_col", "pk_val", "col", "new_val"]
            }
        },
        {
            "name": "db_skill_read",
            "description": "List bundled agent skills, or read one skill body (the same skills the in-app chat uses as its preprompt)",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "Skill name (e.g. databasecraft-workflow). Omit to list all skills." }
                }
            }
        }
    ])
}

/// `db_skill_read` tool body: list skills, or read one skill by name.
pub fn skill_read_tool(args: &Value) -> Value {
    match args["name"].as_str() {
        Some(name) => match skills::skill_read(name) {
            Some(body) => json!({ "success": true, "name": name, "body": body }),
            None => json!({ "success": false, "error": format!("Unknown skill '{name}'") }),
        },
        None => json!({
            "success": true,
            "skills": skills::SKILLS.iter().map(|s| json!({
                "name": s.name,
                "description": s.description,
                "uri": format!("skill://{}/SKILL.md", s.name),
            })).collect::<Vec<_>>(),
        }),
    }
}

/// One `resources/list` entry per bundled skill file.
pub fn resources_list() -> Value {
    json!(skills::SKILLS
        .iter()
        .map(|s| json!({
            "uri": format!("skill://{}/SKILL.md", s.name),
            "name": s.description,
            "mimeType": "text/markdown",
        }))
        .collect::<Vec<_>>())
}

/// `resources/read` body for a skill URI, or `None` for an unknown URI.
pub fn resource_read(uri: &str) -> Option<Value> {
    let name = uri.strip_prefix("skill://")?.strip_suffix("/SKILL.md")?;
    skills::skill_read(name).map(|body| {
        json!({
            "uri": uri,
            "mimeType": "text/markdown",
            "text": body,
        })
    })
}

pub fn call_tool(rt: &Runtime, store: &DatabaseStore, name: &str, args: &Value) -> Value {
    match name {
        "db_status" => rt.block_on(dispatch(Command::Status, store)),
        "db_query" => {
            let sql = args["sql"].as_str().unwrap_or("").to_string();
            rt.block_on(dispatch(Command::Query { sql }, store))
        }
        "db_schema_inspect" => {
            let table = args["table"].as_str().map(|s| s.to_string());
            rt.block_on(dispatch(Command::SchemaInspect { table }, store))
        }
        "db_record_insert" => {
            let table = args["table"].as_str().unwrap_or("").to_string();
            let record = args["record"].clone();
            rt.block_on(dispatch(Command::RecordInsert { table, record }, store))
        }
        "db_export_merge" => {
            let query = args["query"].as_str().unwrap_or("").to_string();
            let target_str = args["target"].as_str().unwrap_or("");
            let name = args["name"].as_str().map(|s| s.to_string());
            match parse_target(target_str) {
                Some(target) => rt.block_on(dispatch(
                    Command::ExportMerge {
                        query,
                        target,
                        name,
                    },
                    store,
                )),
                None => {
                    json!({ "success": false, "error": format!("Invalid export target '{target_str}'") })
                }
            }
        }
        "db_export_datasette" => {
            let output_dir = args["output_dir"].as_str().unwrap_or("").to_string();
            let title = args["title"].as_str().map(|s| s.to_string());
            let include_internal = args["include_internal"].as_bool();
            rt.block_on(dispatch(
                Command::ExportDatasette {
                    output_dir,
                    title,
                    include_internal,
                },
                store,
            ))
        }
        "db_seed_demo" => {
            let name = args["name"].as_str().unwrap_or("").to_string();
            rt.block_on(dispatch(Command::SeedDemo { name }, store))
        }
        "db_vector_search" => {
            let table = args["table"].as_str().unwrap_or("").to_string();
            let vector = args["vector"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_f64().map(|f| f as f32))
                        .collect()
                })
                .unwrap_or_default();
            let metric_str = args["metric"].as_str().unwrap_or("cosine");
            let metric = match metric_str {
                "dot_product" => Some(databasecraft_store::VectorMetric::DotProduct),
                "l2" => Some(databasecraft_store::VectorMetric::L2),
                _ => Some(databasecraft_store::VectorMetric::Cosine),
            };
            let top_k = args["top_k"].as_u64().map(|n| n as usize);
            rt.block_on(dispatch(
                Command::VectorSearch {
                    table,
                    vector,
                    metric,
                    top_k,
                },
                store,
            ))
        }
        "db_hybrid_search" => {
            let vector_table = args["vector_table"].as_str().unwrap_or("").to_string();
            let fts_table = args["fts_table"].as_str().unwrap_or("").to_string();
            let query_text = args["query_text"].as_str().unwrap_or("").to_string();
            let query_vector = args["query_vector"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_f64().map(|f| f as f32))
                        .collect()
                })
                .unwrap_or_default();
            let top_k = args["top_k"].as_u64().map(|n| n as usize);
            rt.block_on(dispatch(
                Command::HybridSearch {
                    vector_table,
                    fts_table,
                    query_text,
                    query_vector,
                    top_k,
                },
                store,
            ))
        }
        "db_rag_embed" => {
            let text = args["text"].as_str().unwrap_or("").to_string();
            let dimensions = args["dimensions"].as_u64().map(|d| d as usize);
            rt.block_on(dispatch(Command::RagEmbed { text, dimensions }, store))
        }
        "db_semantic_search" => {
            let vector_table = args["vector_table"].as_str().unwrap_or("").to_string();
            let fts_table = args["fts_table"].as_str().map(|s| s.to_string());
            let query = args["query"].as_str().unwrap_or("").to_string();
            let dimensions = args["dimensions"].as_u64().map(|d| d as usize);
            let top_k = args["top_k"].as_u64().map(|k| k as usize);
            rt.block_on(dispatch(
                Command::RagAsk {
                    vector_table,
                    fts_table,
                    query,
                    dimensions,
                    top_k,
                },
                store,
            ))
        }
        "db_nlq" => {
            let prompt = args["prompt"].as_str().unwrap_or("").to_string();
            let engine = args["engine"].as_str().map(str::to_string);
            rt.block_on(dispatch(Command::AiNlToSql { prompt, engine }, store))
        }
        "db_semantic_dedupe" => {
            let table = args["table"].as_str().unwrap_or("").to_string();
            let column = args["column"].as_str().unwrap_or("").to_string();
            let threshold = args["threshold"].as_f64().map(|f| f as f32);
            rt.block_on(dispatch(
                Command::AiSemanticDedupe {
                    table,
                    column,
                    threshold,
                },
                store,
            ))
        }
        "db_schema_advisor" => rt.block_on(dispatch(Command::AiSchemaAdvisor, store)),
        "db_generate_synthetic" => {
            let table = args["table"].as_str().unwrap_or("").to_string();
            let count = args["count"].as_u64().unwrap_or(5) as usize;
            let insert = args["insert"].as_bool();
            rt.block_on(dispatch(
                Command::AiGenerateSynthetic {
                    table,
                    count,
                    insert,
                },
                store,
            ))
        }
        "db_ingest_document" => {
            let title = args["title"].as_str().unwrap_or("").to_string();
            let content = args["content"].as_str().unwrap_or("").to_string();
            let tags = args["tags"].as_array().map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            });
            rt.block_on(dispatch(
                Command::AiIngestDocument {
                    title,
                    content,
                    tags,
                },
                store,
            ))
        }
        "db_data_profile" => {
            let table = args["table"].as_str().unwrap_or("").to_string();
            rt.block_on(dispatch(Command::DataProfile { table }, store))
        }
        "db_vacuum" => rt.block_on(dispatch(Command::Vacuum, store)),
        "db_backup" => {
            let path = args["path"].as_str().unwrap_or("").to_string();
            rt.block_on(dispatch(Command::Backup { path }, store))
        }
        "db_diagnose" => rt.block_on(dispatch(Command::Diagnose, store)),
        "db_repair" => {
            let action = args["action"].as_str().unwrap_or("auto").to_string();
            let salvage_path = args["salvage_path"].as_str().map(|s| s.to_string());
            rt.block_on(dispatch(
                Command::Repair {
                    action,
                    salvage_path,
                },
                store,
            ))
        }
        "db_construct" => {
            let blueprint = args["blueprint"].as_str().unwrap_or("").to_string();
            let seed = args["seed"].as_bool();
            let search = args["search"].as_bool();
            rt.block_on(dispatch(
                Command::Construct {
                    blueprint,
                    seed_sample_data: seed,
                    enable_search_indexes: search,
                },
                store,
            ))
        }
        "db_list_blueprints" => rt.block_on(dispatch(Command::ListBlueprints, store)),
        "canvas_query" => {
            let spec_val = args.get("spec").cloned().unwrap_or(Value::Null);
            match serde_json::from_value::<databasecraft_core::canvas::CanvasSpec>(spec_val) {
                Ok(spec) => rt.block_on(dispatch(Command::CanvasQuery { spec }, store)),
                Err(e) => {
                    json!({ "success": false, "error": format!("Invalid CanvasSpec JSON: {e}") })
                }
            }
        }
        "canvas_compile" => {
            let spec_val = args.get("spec").cloned().unwrap_or(Value::Null);
            match serde_json::from_value::<databasecraft_core::canvas::CanvasSpec>(spec_val) {
                Ok(spec) => rt.block_on(dispatch(Command::CanvasCompileSql { spec }, store)),
                Err(e) => {
                    json!({ "success": false, "error": format!("Invalid CanvasSpec JSON: {e}") })
                }
            }
        }
        "db_schema_relations" => {
            let table = args["table"].as_str().unwrap_or("").to_string();
            rt.block_on(dispatch(Command::SchemaRelations { table }, store))
        }
        "db_notifications_list" => {
            let sev_str = args["severity"].as_str();
            let sev = match sev_str {
                Some("info") => Some(databasecraft_core::notifications::NotificationSeverity::Info),
                Some("warning") => {
                    Some(databasecraft_core::notifications::NotificationSeverity::Warning)
                }
                Some("critical") => {
                    Some(databasecraft_core::notifications::NotificationSeverity::Critical)
                }
                Some("disaster") => {
                    Some(databasecraft_core::notifications::NotificationSeverity::Disaster)
                }
                _ => None,
            };
            let unack = args
                .get("unacknowledged_only")
                .and_then(|v| v.as_bool())
                .or(Some(true));
            rt.block_on(dispatch(
                Command::NotificationsList {
                    severity: sev,
                    unacknowledged_only: unack,
                },
                store,
            ))
        }
        "db_notification_ack" => {
            let id = args["id"].as_str().unwrap_or("").to_string();
            rt.block_on(dispatch(Command::NotificationAck { id }, store))
        }
        "db_watchdog_check" => rt.block_on(dispatch(Command::WatchdogCheck, store)),
        "db_update_cell" => {
            let table = args["table"].as_str().unwrap_or("").to_string();
            let pk_col = args["pk_col"].as_str().unwrap_or("").to_string();
            let pk_val = args.get("pk_val").cloned().unwrap_or(Value::Null);
            let col = args["col"].as_str().unwrap_or("").to_string();
            let new_val = args.get("new_val").cloned().unwrap_or(Value::Null);
            rt.block_on(dispatch(
                Command::UpdateCell {
                    table,
                    pk_col,
                    pk_val,
                    col,
                    new_val,
                },
                store,
            ))
        }
        "db_skill_read" => skill_read_tool(args),
        unknown => json!({ "success": false, "error": format!("Unknown tool '{unknown}'") }),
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
    eprintln!("[databasecraft-mcp] Attached to live control channel. Relaying MCP stdio.");

    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    let mut tcp_reader = std::io::BufReader::new(match tcp_stream.try_clone() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("[databasecraft-mcp] Socket clone error: {e}");
            std::process::exit(1);
        }
    });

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
