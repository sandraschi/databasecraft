//! MCP tool catalog and dispatch shared by the MCP server, the CLI and the
//! desktop window: one path from a tool name to `dispatch`.

use crate::{dispatch, models::ExportTarget, skills, Command};
use databasecraft_store::DatabaseStore;
use serde_json::{json, Value};
use tokio::runtime::Runtime;

/// Parse an export target name (`deck`, `deckcraft`, ...).
pub fn parse_target(s: &str) -> Option<ExportTarget> {
    match s.to_ascii_lowercase().as_str() {
        "design" | "designcraft" => Some(ExportTarget::DesignCraft),
        "deck" | "deckcraft" => Some(ExportTarget::DeckCraft),
        "word" | "wordcraft" => Some(ExportTarget::WordCraft),
        "grid" | "gridcraft" => Some(ExportTarget::GridCraft),
        "pdf" | "pdfcraft" => Some(ExportTarget::PdfCraft),
        _ => None,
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
            "name": "db_schema_diff",
            "description": "Compare the open database's schema with another database (file path or postgres:// URL, opened read-only): tables only on one side, and per table the columns, foreign keys and indexes that differ",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "other": { "type": "string", "description": "Path of an existing database file, or a postgres:// URL" }
                },
                "required": ["other"]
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
            "name": "db_batch_insert",
            "description": "Insert many JSON records into one table in a single transaction: all are inserted or none (on any failure nothing is kept and the failing record's index is reported). At most 10000 records per call.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "table": { "type": "string", "description": "Target table name" },
                    "records": { "type": "array", "items": { "type": "object" }, "description": "Records as column-to-value objects; records may name different columns" }
                },
                "required": ["table", "records"]
            }
        },
        {
            "name": "db_transaction",
            "description": "Run several SQL statements in one transaction: all take effect or none (on the first failure everything is rolled back and the failing statement's index is reported). Each statement is one SQL statement with ?1, ?2... placeholders for its params. Returns rows affected per statement. At most 10000 statements per call.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "statements": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "sql": { "type": "string", "description": "One SQL statement" },
                                "params": { "type": "array", "description": "Values bound to ?1, ?2... (optional)" }
                            },
                            "required": ["sql"]
                        }
                    }
                },
                "required": ["statements"]
            }
        },
        {
            "name": "db_text_search",
            "description": "Full-text search over the database's existing tables: one table, or all. A row matches when every word appears in one of its text columns; a trailing * matches a prefix. Uses the table's search index where one exists (ranked, accents ignored, highlighted snippet), else scans its text columns. Returns per table the matching rows, a snippet with the match in [brackets], and has_more for paging.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Words to find, e.g. 'mueller wien' or 'inv*'" },
                    "table": { "type": "string", "description": "Only this table (optional; default all tables)" },
                    "limit": { "type": "integer", "description": "Hits per table (default 20, max 500)" },
                    "offset": { "type": "integer", "description": "Skip this many hits per table, for paging (default 0)" }
                },
                "required": ["query"]
            }
        },
        {
            "name": "db_text_index",
            "description": "Build or rebuild an FTS5 search index for an existing SQLite table so db_text_search on it is fast, ranked and accent-insensitive. The index mirrors the table's text columns (or the columns given) and triggers keep it current. drop=true removes it. The table itself is not changed.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "table": { "type": "string", "description": "Existing table" },
                    "columns": { "type": "array", "items": { "type": "string" }, "description": "Columns to index (optional; default every text column)" },
                    "drop": { "type": "boolean", "description": "Remove the index instead (default false)" }
                },
                "required": ["table"]
            }
        },
        {
            "name": "db_history",
            "description": "Read the version history of a Doltgres (Dolt) server; other databases keep none. op=branches: branches, the current one, uncommitted tables. op=log: commits, newest first (optionally only those that changed `table`). op=diff: from/to are commits, branches or tags (HEAD~1 works, default HEAD to WORKING = uncommitted changes); without `table` the changed tables with row counts, with it the changed rows cell by cell. op=row: every change of the row with primary key `key`, and the commit that last set each cell. op=as_of: the table as it was `at` a commit, branch or date (YYYY-MM-DD means the end of that day). Never changes anything.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "op": { "type": "string", "enum": ["branches", "log", "diff", "row", "as_of"] },
                    "table": { "type": "string", "description": "Table name (required for row and as_of)" },
                    "at": { "type": "string", "description": "Commit, branch or tag; for as_of also a date" },
                    "from": { "type": "string", "description": "diff: older side (default HEAD)" },
                    "to": { "type": "string", "description": "diff: newer side (default WORKING)" },
                    "key": { "type": "object", "description": "row: primary key, e.g. {\"id\": 4}" },
                    "limit": { "type": "integer", "description": "Default 100, max 1000" },
                    "offset": { "type": "integer", "description": "diff with table, as_of: skip rows, for paging" }
                },
                "required": ["op"]
            }
        },
        {
            "name": "db_import_access",
            "description": "Import a Microsoft Access database (.mdb or .accdb, Access 97 to 2019) into a NEW SQLite file. The Access file is only read; the target must not exist yet; the open database is not changed. Tables, keys, indexes and enforced relationships are recreated. The report lists row counts, linked tables, saved queries, VBA modules, forms, and every issue: level error, changed or skipped. Afterwards open the target to query it.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "The .mdb or .accdb file" },
                    "target": { "type": "string", "description": "SQLite / .dbcraft file to create" },
                    "password": { "type": "string", "description": "Password of the Access file (optional; never stored)" }
                },
                "required": ["path", "target"]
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
        "db_schema_diff" => {
            let other = args["other"].as_str().unwrap_or("").to_string();
            rt.block_on(dispatch(Command::SchemaDiff { other }, store))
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
        "db_batch_insert" => {
            let table = args["table"].as_str().unwrap_or("").to_string();
            match args["records"].as_array() {
                Some(records) => rt.block_on(dispatch(
                    Command::BatchInsert {
                        table,
                        records: records.clone(),
                    },
                    store,
                )),
                None => json!({ "success": false, "error": "records must be an array of objects" }),
            }
        }
        "db_text_search" => {
            let query = args["query"].as_str().unwrap_or("").to_string();
            let table = args["table"].as_str().map(str::to_string);
            let limit = args["limit"].as_u64().map(|n| n as usize);
            let offset = args["offset"].as_u64().map(|n| n as usize);
            rt.block_on(dispatch(
                Command::TextSearch {
                    query,
                    table,
                    limit,
                    offset,
                },
                store,
            ))
        }
        "db_text_index" => {
            let table = args["table"].as_str().unwrap_or("").to_string();
            let columns = args["columns"].as_array().map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            });
            let drop = args["drop"].as_bool().unwrap_or(false);
            rt.block_on(dispatch(
                Command::TextIndex {
                    table,
                    columns,
                    drop,
                },
                store,
            ))
        }
        "db_history" => match serde_json::from_value(args.clone()) {
            Ok(query) => rt.block_on(dispatch(Command::History { query }, store)),
            Err(e) => json!({ "success": false, "error": format!("invalid arguments: {e}") }),
        },
        "db_import_access" => rt.block_on(dispatch(
            Command::ImportAccess {
                path: args["path"].as_str().unwrap_or("").to_string(),
                target: args["target"].as_str().unwrap_or("").to_string(),
                password: args["password"].as_str().map(str::to_string),
            },
            store,
        )),
        "db_transaction" => {
            match serde_json::from_value::<Vec<crate::TxStatement>>(args["statements"].clone()) {
                Ok(statements) => rt.block_on(dispatch(Command::Transaction { statements }, store)),
                Err(e) => json!({
                    "success": false,
                    "error": format!("statements must be an array of {{\"sql\", \"params\"}} objects: {e}")
                }),
            }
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
            match serde_json::from_value::<crate::canvas::CanvasSpec>(spec_val) {
                Ok(spec) => rt.block_on(dispatch(Command::CanvasQuery { spec }, store)),
                Err(e) => {
                    json!({ "success": false, "error": format!("Invalid CanvasSpec JSON: {e}") })
                }
            }
        }
        "canvas_compile" => {
            let spec_val = args.get("spec").cloned().unwrap_or(Value::Null);
            match serde_json::from_value::<crate::canvas::CanvasSpec>(spec_val) {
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
                Some("info") => Some(crate::notifications::NotificationSeverity::Info),
                Some("warning") => Some(crate::notifications::NotificationSeverity::Warning),
                Some("critical") => Some(crate::notifications::NotificationSeverity::Critical),
                Some("disaster") => Some(crate::notifications::NotificationSeverity::Disaster),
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
