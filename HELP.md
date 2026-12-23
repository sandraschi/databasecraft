# DatabaseCraft Help & Operator Guide

Pure-Rust relational database, Non-1NF **Relational Canvas** (MIT CSAIL *SIEUFERD* / Ultorg-style nested perspectives), and cross-craft data-merge platform (`databasecraft-core`, `databasecraft-store`, `databasecraft-mcp`, `databasecraft-app`).

## 1. Get Started

1. **Launch the Desktop App**: Run `cargo run -p databasecraft-app -- --control 14113` (or launch `databasecraft-app.exe` from the Start Menu).
2. **Seed a Realistic Demo Dataset**: Open **Domain Constructor** (or run `databasecraft-cli seed-demo --name ecommerce` / `northwind` / `film` / `executive`) to populate a local `.dbcraft` SQLite database with multi-table foreign keys.
3. **Explore the Relational Canvas**: Open the **Relational Canvas** tab to inspect parent rows with nested `1:N` child tables (for example `customers -> orders -> order_items`) in one continuous hierarchical spreadsheet without Cartesian row duplication.
4. **Sprout Relations & Inline Rollups**: Click any discovered forward (`N:1`) or reverse (`1:N`) foreign key to sprout child perspectives or inline human-readable compact joins, and add real-time `SUM` / `COUNT` / `AVG` rollups in parent headers.
5. **Edit Safely & Publish Cross-Craft**: Double-click cells for primary-key write-back with multi-step Undo/Redo, then open **Cross-Craft Export** to emit verified hierarchical payloads for **DesignCraft**, **DeckCraft**, **WordCraft**, **GridCraft**, or **PdfCraft**.

## 2. Functions & Architecture

- **Relational Canvas & SQLite JSON Compiler (`databasecraft-core/src/canvas.rs`)**: Compiles nested visual perspective ASTs into SQLite 3.38+ `json_group_array(json_object(...))` queries in sub-milliseconds.
- **Local-First SQLite & Vector Store (`databasecraft-store`)**: `.dbcraft` WAL-mode SQLite storage with foreign key enforcement, FTS5 full-text search, and in-process hashed word vectors (`Cosine`, `DotProduct`, `L2`; lexical, not a language-model embedding) with Reciprocal Rank Fusion (RRF).
- **PostgreSQL & Doltgres (`databasecraft-store/src/pg.rs`)**: File > Connect to PostgreSQL / Doltgres (host, port, database, user, masked password; never stored; "Encryption (TLS)" sets libpq `sslmode`, with an optional CA file), or `databasecraft-cli <command> --db postgres://user:pass@host:port/db`. Tables, columns, primary and foreign keys come from `information_schema` of the current schema. Values are sent as bound text parameters cast to each column's real type. The Relational Canvas compiles to `json_agg(json_build_object(...))` and uses `ILIKE` for case-insensitive filters. Status reports `engine` (`postgres` or `doltgres`), server version and `dolt_version`. SQLite-only features (vectors, FTS5, profiler, doctor, salvage, imports, saved perspectives) answer "only available for SQLite" on a server. Plain TCP, no TLS yet.
- **Natural-Language Queries (`databasecraft-core/src/llm.rs`, `ai.rs`)**: A local Ollama model turns a question into one SQLite statement; SQLite compiles it (never runs it) and reports whether it is read-only. Settings: `DATABASECRAFT_OLLAMA_URL` (default `http://127.0.0.1:11434`), `DATABASECRAFT_NLQ_MODEL` (default: first installed code-capable family, e.g. `qwen2.5-coder`, never an embedding or `:cloud` model), `DATABASECRAFT_NLQ_ENGINE` (`auto`, `llm`, `keyword`). Without a reachable model, `auto` falls back to the keyword matcher and says why.
- **Turnkey Domain Constructor (`blueprints.rs`, `seed.rs`)**: One-click schemas for `small_business`, `billing`, `club`, `surgery`, `creative_agency`, Northwind Traders, Ecommerce, Film Production, and Executive KPIs.
- **CTO Resident Watchdog & Craft Notification Bus (`notifications.rs`)**: Detects disk starvation and quiescent table mutation anomalies (e.g. `employees`, `roles`) and publishes structured severity events (`info`, `warning`, `critical`, `disaster`).
- **Universal Command Bus & MCP (`databasecraft-mcp`)**: 100% of CLI, MCP stdio (`MCP 2026-07-28`), and desktop UI actions execute through `Command::dispatch` on registered control port `14113`.

## 3. Usage (GUI, CLI & MCP)

- **GUI (`databasecraft-app`)**:
  - Top 8-Menu Bar: `File`, `Edit`, `View`, `Insert`, `Modify`, `Commands`, `Window`, `Help`
  - `Ctrl+K` - Command Palette; `F1` - Keyboard Shortcuts; `F5` - Reload
  - View > Sidebar / Button bar / None switches the navigation; View > Interface Theme picks a skin; View > Language picks English, Deutsch, Francais, Espanol, Japanese, Korean or Chinese (CJK only when a CJK font is installed)
  - Window menu lists every view with its F-key (F2 Canvas, F3 Table Data, F4 SQL Console, F6 RAG, F7 Profiler, F8 Doctor, F9 Constructor, F10 Export, F11 Alerts, F12 Schema); `Ctrl+J` toggles the chat dock
  - Search Tables (sidebar): type words to find the rows that contain all of them, in every table or one. Results show where each word matched; "Index for faster search" gives a SQLite table a search index (faster, ranked, accents ignored: "muller" finds "Müller"), "Remove index" takes it away. CLI: `databasecraft-cli text-search "muller wien" --db shop.dbcraft`, `databasecraft-cli text-index --table customers --db shop.dbcraft`
  - History (sidebar; Doltgres servers only): click a commit to see which tables it changed, a table to see the rows, "Who changed this row?" to see who last set each cell. Compare any two commits or branches, or show a table as it was on a date (the end of that day, in the server's clock). Changes made here or elsewhere stay "not committed yet" until somebody commits them; Commit... takes all of them, with your message, after asking. CLI (read-only, JSON): `databasecraft-cli history log --db postgres://...`, `history diff --from HEAD~1 --to HEAD --table customers`, `history row customers --key id=4`, `history as-of customers 2026-12-23`
  - Many changes at once, all or none (CLI and MCP): `databasecraft-cli batch-insert --table people --records @people.json` inserts every record or none; `databasecraft-cli transaction --statements '[{"sql":"UPDATE accounts SET balance = balance - ?1 WHERE id = ?2","params":[30,1]}, ...]'` runs the statements together and rolls all of them back if one fails
  - Schema view, "Compare with another database": pick a file, a saved connection or type a postgres:// URL to see which tables, columns, foreign keys and indexes differ ("here" is the open database, "there" the other one, which is only read). Same from the CLI: `databasecraft-cli diff --db1 a.dbcraft --db2 b.dbcraft`
  - SQL console: "Export CSV..." next to a result (also File > Export > Export Query Result as CSV) saves every row of the last result as CSV (UTF-8 with BOM, so Excel shows umlauts; NULL is an empty field)
  - File > Saved Connections (the Connections view): keep databases by name, open one with a click, Check all to see which are reachable and healthy. Server entries never keep the password; opening one fills in the Connect dialog and asks for it
  - Settings (Edit > Preferences) holds the skin, the local model and the canvas density
  - Drag column dividers to resize (double-click to reset); drag headers to reorder and recompile the live perspective AST.
- **CLI (`databasecraft-cli`)**:
  ```powershell
  databasecraft-cli status
  databasecraft-cli watchdog
  databasecraft-cli notifications
  databasecraft-cli seed-demo --name ecommerce
  databasecraft-cli schema-relations --table categories
  databasecraft-cli query --sql "SELECT id, name FROM categories;"
  databasecraft-cli export-merge --query "SELECT sku, title, price, hero_image FROM products;" --target designcraft
  databasecraft-cli skills
  ```
- **MCP (`stdio`)**: Run `databasecraft-cli mcp` (pure JSON-RPC 2.0 on `stdout`).

## 4. Tips & Tricks

- **Compact Joins Over Raw Foreign Keys**: Enable compact joins to project `customers.company_name` directly inline instead of opaque numeric `customer_id` columns.
- **Density Control**: Switch between `Compact`, `Standard`, and `Relaxed` matrix density for 24/7 second-monitor executive cockpit viewing.
- **Smart Cell Formatting**: Currency columns (`$1,850.00`), order/delivery status pills, tabular numerals, and monospace timestamps format automatically.
- **Try it on demo data first**: `databasecraft-cli seed-demo --name ecommerce` (or `northwind`,
  `film`, `executive`) fills a database to explore.
- **Undo is multi-step**: cell edits write back by primary key, and Undo/Redo walk them back one
  by one.
- **Check builds without a GPU**: `cargo run -p databasecraft-app -- --smoke`.

## Importing a Microsoft Access Database

File > **Import Access Database...** copies an `.mdb` or `.accdb` file into a new database file and opens it. The Access file is only read. If it has a password, type it in the dialog; it is used once and not stored.

Afterwards a report shows what did not carry over exactly. It is saved inside the new file: File > **Access Import Report...** opens it again.

- **Imported:** tables, primary keys, unique and other indexes, relationships that Access enforces (with their cascade rules), simple default values.
- **Imported in a changed form:** calculated columns (the values, not the formula), multi-value fields (a JSON list), attachments (the files go to a table named `<Table>_<Column>`), Currency or Decimal columns with a value too long for a SQLite number (kept as text, so sorting and sums on them need a CAST).
- **Not imported:** linked tables (the report says which file or server they point to; import that file as well), validation rules, relationships Access does not enforce, forms, reports and macros.
- **To read and copy only:** saved queries and VBA code. They do not run here.

Old `.mdb` files with a database password open without asking: that format does not encrypt the data.

CLI: `databasecraft-cli import-access old.accdb --to new.dbcraft` prints the report as JSON. A password is read from the environment variable `DATABASECRAFT_ACCESS_PASSWORD`.

## 5. Common Pitfalls & Safety

- **Zero-Unwrap Policy**: Workspace compiles under `#![deny(clippy::unwrap_used)]`; every failure returns a typed `DatabaseCraftError`.
- **Quiescent Table Auditing**: Mutating low-churn tables (`employees`, `roles`) triggers CTO Watchdog audit notifications automatically.
- **Headless CI Verification**: Always verify desktop builds without a GPU via `cargo run -p databasecraft-app -- --smoke`.

## 6. Planned Extensions

- **DuckDB analytics** over Parquet/CSV and **MySQL/Dolt** on demand.
- **Real semantic embeddings** via a local Ollama model next to the lexical hashed vectors.
- An **OS keychain** option for server passwords.
- **Chat tool calling** with confirm cards for writes (the chat dock answers questions today and never changes data).

## 7. Other Crafts

- **DesignCraft**: catalog spreads from `db_export_merge --target designcraft`.
- **DeckCraft**: board slides from perspective queries.
- **WordCraft**: mail-merge contracts from customer/order rows.
- **GridCraft**: sheet-shaped exports of flat query results.
- **PdfCraft**: print-ready snapshots via Datasette exports.
- Boundaries: DatabaseCraft never edits another craft's files; it hands over payloads and JSON the sibling renders.

## 8. Deep Docs & Crate Sub-READMEs

- Crate Docs: [databasecraft-core](crates/databasecraft-core/README.md), [databasecraft-store](crates/databasecraft-store/README.md), [databasecraft-mcp](crates/databasecraft-mcp/README.md), [databasecraft-app](crates/databasecraft-app/README.md)
- Architecture Docs: [CFO Relational Canvas](docs/CFO_RELATIONAL_CANVAS.md), [CTO Resident Watchdog](docs/CTO_RESIDENT_WATCHDOG.md), [PRD](docs/PRD.md), [Cross-Craft Flows](docs/CROSS_CRAFT_FLOWS.md), [RAG Facility](docs/RAG_FACILITY.md)
