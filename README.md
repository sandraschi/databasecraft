# DatabaseCraft

![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)
![Rust 1.90+](https://img.shields.io/badge/rust-1.90%2B-orange?logo=rust)
![MCP stdio](https://img.shields.io/badge/MCP-stdio-purple)
![ArtCraft harness](https://img.shields.io/badge/ArtCraft-harness-green)

**DatabaseCraft** is the pure-Rust relational database, schema engine, and dynamic data-merge platform built for the **Storytold ArtCraft** creative ecosystem and the **24/7 Executive/CFO Relational Cockpit**.

> **User Guide & Owner's Manual**: Start with the task-oriented [**User Guide**](docs/guide/index.md), or download the offline [**EPUB 3 e-book**](https://github.com/sandraschi/databasecraft/releases/download/v0.5.0/databasecraft-manual-v0.5.0.epub) (Apple Books, Kindle, Kobo, Calibre) or [**Print-Ready A5 PDF**](https://github.com/sandraschi/databasecraft/releases/download/v0.5.0/databasecraft-manual-v0.5.0.pdf) ([source files](docs/booklet/)).

```
                           [ DatabaseCraft ] (Control Port 14113)
                           /        |        \               \
                          v         v         v               v
                    DesignCraft  DeckCraft  WordCraft     CFO 24/7 Cockpit
                  (Catalog Spread) (Live Deck) (Mail Merge) (Relational Canvas)
```

## Install

Tell Claude, Cursor, Antigravity, or OpenCode: **Install databasecraft from github sandraschi.**

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\install-craft.ps1
```

Installs the Windows app and the CLI (Start Menu shortcut, CLI on the user PATH). `-RegisterClients` also registers the MCP exe with the IDEs that are installed. `-Clients cursor,claude-desktop` limits that list. `-Mcpb` installs the Claude Desktop extension bundle.

---

## What is DatabaseCraft?

DatabaseCraft solves the classic chasm between **spreadsheets** (which cannot handle plural $1:N$ relationships without VLOOKUP spaghetti) and **traditional SQL tools** (which duplicate rows via Cartesian join explosion).

Inspired by the MIT CSAIL *Relational Canvas* research (*SIEUFERD*) and commercialized by tools like Ultorg ($35/mo), DatabaseCraft brings **Non-1NF hierarchical perspectives** directly to desktop Rust:
* **Nested Subqueries Without Row Duplication**: View Parent Entities, nested Invoices, and nested Line Items in a single continuous visual spreadsheet.
* **1-Click Relation Sprouting**: Discover forward ($N:1$) and reverse ($1:N$) foreign keys and sprout them into child tables with one click.
* **Contextual Inline Rollups**: Real-time atomic metrics (`SUM`, `COUNT`, `AVG`) calculated directly within parent headers.
* **24/7 Executive Cockpit**: Ultra-lightweight (sub-30MB RAM), zero-panic Rust engine running continuously on a CFO's second monitor.
* **Cross-Craft Dynamic Publishing**: Stream verified hierarchical data directly into **DesignCraft** catalogs, **DeckCraft** board slides, and **WordCraft** contracts.

---

## Features

- **Pure-Rust & Zero-Panic Policy**: Workspace-wide `#![deny(clippy::unwrap_used)]`. Every error is a strongly typed `Result<T, DatabaseCraftError>`.
- **Relational Canvas & SQLite JSON Compiler**: Compiles nested visual perspective ASTs into high-performance SQLite 3.38+ `json_group_array(json_object(...))` queries in sub-milliseconds.
- **Embedded & Local-First**: SQLite-backed `.dbcraft` storage with WAL mode, foreign key enforcement, and hashed word vectors (`Cosine`, `DotProduct`, `L2`; lexical feature hashing, not a language-model embedding).
- **Natural-Language Queries via a Local Model**: Ask in plain language; a local Ollama model writes one SQLite statement, SQLite compiles it without running it, and the UI says which engine answered and whether the statement changes data (writes need an explicit confirmation). Falls back to a keyword matcher, labelled as such, when no model is reachable. Cloud models are never picked automatically.
- **Open Your Own Databases**: File > Open any existing `.sqlite` / `.db` / `.dbcraft` file (its journal mode is left untouched), New database file, Save Copy As, and a per-user Open Recent list.
- **Universal Command Bus (`Command::dispatch`)**: 100% of CLI subcommands, MCP `tools/call`, and desktop UI actions dispatch through the exact same typed Rust bus.
- **Agent-Ready MCP Server**: Built-in line-delimited stdio Model Context Protocol (`MCP 2026-07-28`) server on registered control port `14113`.
- **Turnkey Domain Constructor**: Instantly construct battle-tested schemas for `small_business`, `billing` (Stripe mirror), `club`, `surgery`, and `creative_agency`.

---

## Feature matrix

Last reviewed: 2026-12-23. Detail for every row lives in [`docs/gaps.md`](docs/gaps.md) and [`docs/TIERED_PLAN.md`](docs/TIERED_PLAN.md).

| Feature | Status | Notes |
|---|---|---|
| SQLite engine (WAL, foreign keys) | Implemented | Reference backend |
| Universal `Command::dispatch` bus | Implemented | CLI, MCP and GUI route through it |
| Relational Canvas + SQLite JSON compiler | Implemented | Sub-millisecond nested queries, no row duplication |
| Relation sprouting (forward + reverse FK) | Implemented | One-click from information schema / FK graph |
| In-place cell editing + Undo/Redo | Implemented | Primary-key write-back, bound parameters |
| Compact joins (FK label inlining) | Implemented | Scalar subqueries, no Cartesian inflation |
| Column resize, reorder, tri-state sort | Implemented | Pixel-synced matrix, density presets |
| 8-menu bar + 10-item Help | Implemented | craft-biz-ui `Shell`: standard File/Edit/View/Window/Help, `Ctrl+K` palette, Help suite, Bundled Skills |
| Switchable sidebar / button bar | Implemented | View > Sidebar / Button bar / None, grouped nav with badges |
| Interface translations (7 locales) | Implemented | en, de, fr, es, ja, ko, zh for everything the window paints and for the user guide; all non-English text is machine-translated and unreviewed ([docs/i18n.md](docs/i18n.md)) |
| Dashboard home tab | Implemented | KPI cards, quick actions, recent databases, watchdog glance |
| Chat dock (Ctrl+J) | Implemented | Local Ollama Q&A over the skill and live status; answers, never writes |
| Local-model settings | Implemented | Ollama URL, discovered model picker, engine radio, persisted per user |
| Cockpit skins (11) | Implemented | Shared craft-biz-ui palettes, View > Interface Theme and the Settings view |
| Bundled skill + MCP resources | Implemented | `skill://` URIs, `db_skill_read`, CLI `skills` commands |
| CLI + MCP stdio server (port 14113) | Implemented | `databasecraft-cli`, MCP 2026-07-28 |
| File Open / New / Save Copy As / Recent | Implemented | Real files; journal mode untouched on open |
| Natural language to SQL via local Ollama | Implemented | Write statements need GUI confirmation; keyword fallback is labelled |
| Cross-craft export payloads | Implemented | DesignCraft, DeckCraft, WordCraft, GridCraft, PdfCraft |
| Deterministic seed datasets | Implemented | Northwind, ecommerce, film, KPI |
| CTO watchdog + notification bus | Implemented | Quiescence anomaly detection, ring buffer |
| PostgreSQL / Doltgres connector | Partial | Browse, query, edit, canvas and NLQ work; no vectors, FTS5, profiler, doctor, salvage, CSV/JSON import or saved perspectives; password never stored |
| Canvas SQL dialects | Partial | SQLite emitter plus `sqlite_to_postgres` rewrite; no per-dialect emitters yet |
| Vector + keyword search | Partial | Lexical hashed word vectors + FTS5 BM25; no model embeddings yet |
| Version history (Doltgres) | Implemented | "History" view, MCP `db_history`, CLI `history`: commits, changed tables and rows between any two versions, who last changed each cell of a row, tables as of a commit or date; the view also switches branches and commits, after asking. No merging and no creating of branches |
| Saved connections | Implemented | File > Saved Connections: files and servers by name, open with a click, Check all (tables, Doctor verdict); passwords never saved |
| CSV export of query results | Implemented | SQL console "Export CSV..." and File > Export: RFC 4180, CRLF, UTF-8 BOM for Excel |
| Schema diff | Implemented | Schema view "Compare with another database" (file, saved connection or postgres:// URL, read-only), MCP `db_schema_diff`, CLI `diff --db1 --db2`: tables, columns (type, NOT NULL, default, PK), foreign keys, SQLite indexes |
| Transactions and batch insert | Implemented | MCP `db_transaction` (statements with bound params) and `db_batch_insert` (records into one table), CLI `transaction` / `batch-insert` (inline JSON or @file): all or nothing, failing index reported, up to 10000 per call; SQLite tested, Postgres test needs a server |
| Full-text search over existing tables | Implemented | "Search Tables" view, MCP `db_text_search` / `db_text_index`, CLI `text-search` / `text-index`: every word in any text column, prefix with `*`, all tables or one; works on any table without setup (scan; Postgres too), SQLite tables can get an FTS5 index (ranked, accents ignored, snippets, kept current by triggers) |
| TLS for server connections | Implemented | Connect dialog "Encryption (TLS)", or `sslmode` (`disable`, `prefer`, `require`, `verify-ca`, `verify-full`) and `sslrootcert` in the connection string, as in libpq; default `prefer`: encrypts if the server offers it, without checking the certificate; Status reports `tls`; tested on PostgreSQL 16, not yet on Doltgres |
| DuckDB file analytics | Planned | Tier 5.4 |
| MySQL / Dolt connector | Planned | On demand only, Tier 5.5 |
| Access (`.mdb` / `.accdb`) import | Implemented | File > Import Access Database, MCP `db_import_access`, CLI `import-access`: tables, keys, indexes, enforced relationships, attachments and multi-value fields into a new SQLite file; the Access file is only read. Saved queries and VBA source are kept as text to read, not run; forms, reports and macros are listed, not converted. A report names everything changed or skipped. Checked against Access itself for Access 2000 and 2007+ files, not yet for Access 97; no Postgres target |
| Real semantic embeddings | Planned | Ollama option next to hashed vectors |
| Chat tool calling | Planned | dock answers questions today, writes stay in the NLQ console with confirmation |

---

## Quickstart

### 1. Status & Schema Discovery
```powershell
# Show status and registered control port 14113
cargo run -p databasecraft-mcp -- status

# Run CTO resident watchdog check (detects disk starvation, quiescence churn anomalies)
cargo run -p databasecraft-mcp -- watchdog

# List active notifications from the Craft Notification Bus
cargo run -p databasecraft-mcp -- notifications

# Seed deterministic ecommerce catalog
cargo run -p databasecraft-mcp -- seed-demo --name ecommerce

# Discover forward (N:1) and reverse (1:N) relations for a table
cargo run -p databasecraft-mcp -- schema-relations --table categories
```

### 2. Execute Relational Canvas Perspectives
```powershell
# Query raw table
cargo run -p databasecraft-mcp -- query --sql "SELECT id, name FROM categories;"

# Export formatted multi-app merge for DesignCraft
cargo run -p databasecraft-mcp -- export-merge --query "SELECT sku, title, price, hero_image FROM products;" --target designcraft

# Run MCP server over stdio for AI agents
cargo run -p databasecraft-mcp -- mcp
```

### 3. Launch Desktop GUI (or Headless CI Verification)
```powershell
# Run desktop app in headless smoke verification mode
cargo run -p databasecraft-app -- --smoke

# Launch native GPU desktop application
cargo run -p databasecraft-app

# The same, and let local programs of this user work on the open database
# (closed by default; needs the token the window writes to the settings folder)
cargo run -p databasecraft-app -- --control 14113
databasecraft-cli mcp --attach 14113
```

---

## Deep Documentation

* 📄 [**DatabaseCraft Help & Operator Guide**](HELP.md) - Quickstart tour, Relational Canvas walkthrough, CLI/MCP cheatsheet, and safety rules.
* 📄 **Crate Sub-READMEs**: [`databasecraft-core`](crates/databasecraft-core/README.md) · [`databasecraft-store`](crates/databasecraft-store/README.md) · [`databasecraft-mcp`](crates/databasecraft-mcp/README.md) · [`databasecraft-app`](crates/databasecraft-app/README.md)
* 📄 [**The CFO & Executive 24/7 Relational Cockpit**](docs/CFO_RELATIONAL_CANVAS.md) - Operational and architectural guide for running continuous financial perspectives.
* 📄 [**The CTO Resident Operations Watchdog**](docs/CTO_RESIDENT_WATCHDOG.md) - Autonomous database health, quiescence anomaly detection, and Craft Notification Bus.
* 📄 [**Product Requirements Document (PRD)**](docs/PRD.md) - 5-tier system architecture, functional specs (F1-F35), and containment rules.
* 📄 [**Cross-Craft Multi-App Integration**](docs/CROSS_CRAFT_FLOWS.md) - Export payload specifications for DesignCraft, DeckCraft, WordCraft, GridCraft, and PdfCraft.
* 📄 [**Hybrid RAG & Vector Facility**](docs/RAG_FACILITY.md) - In-process hashed word vectors and SQLite FTS5 Reciprocal Rank Fusion (RRF).

---

## Status & Lineage

**Does today:** 
- Core/Store/MCP/App crates compiling under strict `#![deny(clippy::unwrap_used)]`.
- Runs inside the shared craft-biz-ui `Shell`: 8-menu bar (`File`, `Edit`, `View`, `Insert`, `Modify`, `Commands`, `Window`, `Help`), switchable sidebar / button bar, skins, Help suite, command palette (`Ctrl+K`), shortcuts (`F1`), status bar.
- Interface in 7 languages (craft-i18n catalogs in `crates/databasecraft-core/i18n/`), see [docs/i18n.md](docs/i18n.md).
- Relational Canvas AST, SQLite JSON query compiler, and relation sprouter.
- Interactive column resizing with real-time divider drag handles, pixel-perfect cell alignment down all matrix rows, and double-click auto-reset.
- Drag-and-drop column reordering with cursor grab feedback, floating drag badges, animated drop target indicators, and live perspective AST recompilation.
- In-place cell editing with primary key write-back, multi-step Undo/Redo stack, and quiescent mutation auditing.
- Compact Joins (foreign key inlining) projecting human-readable names (`customers.company_name` for `orders.customer_id`) via scalar subqueries.
- Continuous Spanned Spreadsheet Matrix with multi-tier table ownership headers, tri-state interactive column header sorting, 1px hairline borders, and density control (Compact, Standard, Relaxed).
- Smart cell auto-formatter: currency commas (`$1,850.00`), delivery/order status pill badges, tabular numeric alignment, and monospace dates.
- Realistic commercial demo datasets: Northwind Traders (`customers -> orders -> order_items`), Ecommerce, Film Production, and Executive KPIs.
- Generalized Craft Notification Bus with severity levels (`info`, `warning`, `critical`, `disaster`) and ring buffer.
- Autonomous CTO Watchdog with quiescent table mutation anomaly detection (e.g. `employees`, `roles`).
- Desktop GUI with 11 integrated tabs: `Table Data`, `✨ Relational Canvas`, `SQL & NLQ Console`, `Schema ERD`, `AI Copilot`, `RAG Vectors`, `Profiler`, `Doctor`, `Domain Constructor`, `Cross-Craft Export`, `🚨 Alerts & Watchdog`.
- File menu that works on real files: Open (Ctrl+O), New In-Memory (Ctrl+N), New Database File (Ctrl+Shift+N), Open Recent, Save Copy As, Save Perspective (Ctrl+S). The control port follows the database open in the GUI.
- Dashboard home tab with KPI cards, quick actions and recent databases; chat dock (Ctrl+J) backed by a local Ollama model; local-model settings with discovered model picker; 11 cockpit skins with a persisted picker.
- 10-item Help menu with a tabbed Help Center (Get Started, Usage, Tips, Pitfalls, Planned Extensions, Bundled Skills, Docs) and one embedded skill served over MCP `skill://` URIs.
- Natural-language to SQL through a local Ollama model (`DATABASECRAFT_OLLAMA_URL`, `DATABASECRAFT_NLQ_MODEL`, `DATABASECRAFT_NLQ_ENGINE=auto|llm|keyword`), keyword fallback clearly labelled.
- All write paths use bound parameters; database salvage copies BLOBs losslessly.
- 188 automated tests passing (2026-12-29, `cargo test --workspace`), plus live tests run on demand: Ollama (`cargo test -p databasecraft-core --test nlq_llm_tests -- --ignored live_ollama`) and Postgres/Doltgres servers (`DATABASECRAFT_TEST_PG_URL` / `DATABASECRAFT_TEST_DOLTGRES_URL`, see `crates/databasecraft-core/tests/postgres_tests.rs`).

- PostgreSQL and Doltgres (Dolt's Postgres-compatible server): File > Connect to PostgreSQL / Doltgres, or `--db postgres://user:pass@host:port/db` on the CLI/MCP binary. Browse, query, edit cells and records, Relational Canvas (nested relations via `json_agg`), NLQ in PostgreSQL dialect. Dolt is detected (`dolt_version()`); Vacuum runs `dolt_gc()` there. Tested against Postgres 17 and Doltgres containers. Plain TCP only (no TLS yet); the password is never stored.

**Does not do yet** (see [`docs/TIERED_PLAN.md`](docs/TIERED_PLAN.md), Tier 5):
- On Postgres/Doltgres: no vector store, FTS5 search, data profiler, doctor/repair, salvage, CSV/JSON import or saved perspectives (they are SQLite features; they say so instead of failing oddly). TLS: see `sslmode` in the table above.
- DuckDB and MySQL/Dolt are planned, not built.
- The vector features are lexical (hashed words), so "similar" means shared words, not shared meaning.
- MCP stdio framing (`MCP 2026-07-28`) + TCP Plane 2 on control port `14113` (off unless started with `--control`, token required).

**Lineage:**  
Storytold ArtCraft ([storytold/artcraft](https://github.com/storytold/artcraft) - *"the IDE for artists"*) was the starting point. The 16 craft apps in the Storytold stable each ship one binary that is both human CLI and agent MCP server (stdio), headless-first, with `run.json` and report artifacts. DatabaseCraft provides the relational keystone for this ecosystem.
