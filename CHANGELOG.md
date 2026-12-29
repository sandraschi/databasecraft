# Changelog

All notable changes to **DatabaseCraft** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

---

## [Unreleased]

## [0.9.0] - 2026-12-29

### Added
- Every text the window paints is translated in all seven languages: also errors, watchdog alerts, advisor findings, import reports, query explanations and skin names, which were English before. The user guide in Help is translated too. All translations are by machine and unreviewed.
- `--skin`, `--dark`, `--light` and `--lang` work for DatabaseCraft's own pages. They apply to that run and are not saved.
- The watchdog check measures the database file, its write-ahead log and the free space on the drive, and raises an alert at the limits: file over 100 MB (critical over 500 MB), log over 32 MB, less than 500 MB free (disaster under 50 MB). The result also lists the changes per watched table.

### Security
- The live control port ran any SQL for anyone who could reach it, probably including web pages. It is now closed unless the window is started with `--control PORT`, and a client must first send a token that the window writes to the user's settings folder. `databasecraft-cli mcp --attach` does this itself; other clients must be changed (`docs/CROSS_CRAFT_FLOWS.md`).

### Fixed
- The programs did not start on a PC without the Visual C++ runtime (VCRUNTIME140.dll). It is now built in.
- The app opened a console window beside its own.
- The setup asks to close running copies instead of failing on locked files.
- Skins: the menu bar, sidebar and status bar now always wear the same skin as the page. The Light / Dark button in the status bar changes the skin; before, it changed the bars only and could leave them unreadable.
- "Animate backdrop" now stops the movement. A moving backdrop redraws about 8 times a second instead of continuously.
- Tables and text pages have a solid sheet behind them, so nothing has to be read against a patterned backdrop.
- Doctor and Schema cards were laid out as one long line; long labels ran out of the window in several views.
- The Alerts view always said "0 notifications (nominal)" after a scan. It now shows the number of new alerts and the worst severity.
- The storage and table cards in the Alerts view never showed a figure. They now show what the scan measured, each table with its own limit, and "Not available" for the storage of in-memory and server databases. The view no longer claims to monitor round the clock: a scan runs when you start it.
- Alert times were seconds since 1970; they are now dates.
- Several alerts at once painted red "First use of widget ID" warnings over the cards.
- **Data loss:** editing a cell in a table with a two-part key changed every row that shared the first part. An edit now changes exactly one row or fails.
- **Data loss:** with the key column hidden, an edit used the row number as key and could change another record. It is now refused.
- An edit that found no row reported success. It now fails.
- Edits in the window and in `update-cell` guessed types: "007" became 7, "+43..." lost its plus, "1e5" became 100000.0, "null" became empty. Text columns now keep what was typed. In the window, NULL in capitals empties a cell; on the command line `null` does, and `'"null"'` is the word.
- Pressing Enter on an unchanged cell writes nothing. Undo restores the exact old value, also NULL.
- Cells with binary data can no longer be overwritten with text.
- `transaction` could report a rollback that did not happen when a statement ended the transaction itself. Statements such as COMMIT are now refused before anything runs.
- Salvage reported HEALTHY after losing tables. It now copies all tables, rows, indexes, views, triggers and search indexes, lists what it could not copy, and then reports INCOMPLETE. It no longer writes into an existing file.
- After an independent review: salvage says when pages of the source are damaged (rows could go missing under a HEALTHY report), reads the tables instead of a stale index, and counts rows that a conflict clause would drop. Plain numbers imported from CSV into a column without a type (or typed BLOB) stay numbers; codes such as 12E4 stay text. Undoing a change of the key itself works, and an undo that fails says so and does not block earlier ones. A view cannot be edited cell by cell, because a trigger behind it could write unseen. Commands that end a transaction are also found behind comments that only PostgreSQL reads that way; `PREPARE` is refused inside `transaction`.
- A failed CSV or JSON import left a transaction open, so later work was lost on closing. It is now rolled back.
- CSV import keeps codes, phone numbers and very long numbers as text.
- The watchdog failed on every PostgreSQL / Doltgres server, because it asked for the SQLite-only doctor.
- The Access import windows open in the middle instead of on top of the menu bar.

### Changed
- CLI `diff --db1 --db2` now uses the same engine: also reports NOT NULL/default/PK, foreign key and index differences, matches names ignoring case, and fails on a missing file instead of creating an empty one. Its JSON output changed shape (`diff.tables_only_left` etc. instead of `tables_added`/`tables_removed`/`tables_modified`).
- Doctor view reworked: plain-language check result and problem list, each repair says whether it changes no data, deletes rows, or writes a new file; "Delete broken rows" and "Repair all" ask before deleting; the last repair is summarised in words with the raw output under Details. Moved to `gui/view_doctor.rs`.
- `gui/view_ops.rs` split: constructor and export views in `view_build.rs`, alerts in `view_alerts.rs`.
- Canvas grid split: band (`canvas_band.rs`), column headers (`canvas_headers.rs`) and record rows (`canvas_row.rs`) are functions over a read-only `GridCtx` and a `GridActions` list applied after drawing.
- craft-biz pinned to v0.3.11 (v0.3.8 before that): the shell's own menus, Help and Preferences follow all seven locales (were de/en only).
- The window now runs inside the shared craft-biz-ui `Shell` (`SuiteApp`): standard menu bar, View > Sidebar / Button bar / None, View > Interface Theme, Help suite, command palette, shortcuts, status bar, File > Open / Recent through the shell opener. The hand-rolled menu bar, rail, top bar and dialogs are gone.
- Preferences is now the Settings view (skin, local model, canvas density).
- `gui.rs` (2.4k lines) and `gui/view_canvas.rs` (1.8k lines) split into `gui/{files,actions,cells,canvas_edit,canvas_state,canvas_bar,canvas_grid,panels}.rs`.
- `gui.rs` split: views live in `gui/view_*.rs`; MCP tool catalog moved to `databasecraft-core::tools`; control channel moved to `control.rs`.

### Added
- Version history on Doltgres servers: "History" view, MCP tool `db_history`, CLI `history branches|log|diff|row|as-of`. Commits, changed tables and rows between two versions, who last changed each cell (a merge names the original author), tables as of a commit or date. The view switches branches and commits after asking. The watchdog reports commits of the last 24 hours to quiescent tables, with their author.
- Microsoft Access import: File > Import Access Database, MCP tool `db_import_access`, CLI `import-access <file> --to <target>`. Reads `.mdb` / `.accdb` (also password-protected `.accdb`) with the `jetdb` crate and writes a new SQLite file with tables, keys, indexes, enforced relationships, attachments and multi-value fields. The report (also as JSON) lists everything changed or skipped and stays in the new file with the saved queries and VBA source (hidden table `_dbcraft_access_import`). Tested against files written and read back by Access itself (`scripts/make_access_fixtures.ps1`, `scripts/make_access_vba_fixture.ps1`).
- TLS for PostgreSQL / Doltgres connections: "Encryption (TLS)" in the connect dialog and in saved connections, `sslmode` (`disable`, `prefer`, `require`, `verify-ca`, `verify-full`) and `sslrootcert` in connection strings, as in libpq. The default is now `prefer`: encrypt when the server offers it. After connecting, the status bar says whether the connection is encrypted; `engine_info` / Status has `tls`.
- Full-text search over existing tables: "Search Tables" view, MCP tools `db_text_search` and `db_text_index`, CLI `text-search` and `text-index`. Any table can be searched without setup; SQLite tables can get an FTS5 index (hidden `_dbcraft_fts_<table>`, external content, triggers) for ranked, accent-insensitive search with snippets. `DatabaseStore::query_params` runs a SELECT with bound values on SQLite and Postgres.
- Transactions and batch insert: MCP tools `db_transaction` and `db_batch_insert`, CLI `transaction` and `batch-insert` (JSON inline or `@file`, exit code 1 on failure), commands `db.transaction` / `db.batch_insert`. All or nothing on SQLite and Postgres (BEGIN/COMMIT, ROLLBACK on the first failure), values bound, failing index reported, at most 10000 per call.
- Schema diff: Schema view "Compare with another database", MCP tool `db_schema_diff`, engine in `databasecraft-core::schema_diff` (columns incl. NOT NULL/default/PK, foreign keys, SQLite indexes; names case-insensitive; other side read-only).
- CSV export of query results: SQL console "Export CSV..." and File > Export > Export Query Result as CSV. RFC 4180 quoting, CRLF, UTF-8 BOM, NULL as empty field (`databasecraft-core::csv_export`).
- Saved connections (File > Saved Connections, Connections view): SQLite files and servers by name in `connections.json` beside `recent.json`; Open, Check, Check all (reachable, tables, Doctor verdict), Remove. Passwords are never saved.
- Test: Doctor repairs that delete rows ask first; Cancel keeps the rows, confirming deletes them (real pointer clicks).
- Interface translations with craft-i18n: en, de, fr, es, ja, ko, zh (non-English machine, unreviewed) plus en-XA and ar-XB pseudo-locales (`scripts/pseudo_locales.py`); View > Language with Auto.
- Every view body, dialog, status message and the chat dock translated (400 strings, 6 plurals; non-English machine, unreviewed).
- Test: real pointer clicks open the View menu and switch the sidebar view.
- Test: the shell menu bar, Help suite, nav modes, language list and menu parity/tofu check.

### Fixed
- A server password containing a space was partly shown in the connection label and in "could not connect" messages (`key=value` strings and the connect dialog). Labels now go through a real parser; `?password=` in a URL is hidden too.
- Server connection errors name the cause (untrusted certificate, server without TLS, connection refused).
- SQLite tables whose names contain spaces or other punctuation ("Order Items") could not be inspected: `table_schema` refused the name, so the Schema view, schema diff and anything calling `inspect_all` failed on such databases. The name is now bound to `pragma_table_info` instead of pasted into the SQL.
- Unused dependencies (`clap` in app, `chrono` in store; `uuid` moved to core dev-dependencies).

## [0.8.0] - 2026-12-12

### Fixed
- File menu items "New In-Memory Database", "Open SQLite Database...", "Open Recent" and "Save Perspective Snapshot" only set a status message. They now work; the recent list no longer shows four invented seed names.
- Record insert/update/delete, synthetic data, document ingest and backup spliced values into SQL text; all now use bound parameters.
- `salvage_to` turned every BLOB into `0x...` hex text in the rescued database; it now copies native values.
- Synthetic data generation reported `inserted: true` even when every insert failed; it now reports `inserted_rows` and `insert_errors`.
- Keyword NLQ always reported 92% confidence; it now reports a rough match strength and is labelled as the keyword engine.
- Licenses dialog listed stale dependency versions.

### Added
- Natural-language to SQL through a local Ollama model, validated by SQLite without execution, one repair retry with the SQLite error, keyword fallback with reason, write statements flagged and requiring confirmation in the GUI, background thread so the window stays responsive.
- `DatabaseStore::open_existing` (no file creation, no journal-mode change), `execute_params`, `insert_params`, `execute_raw_params`, `query_raw`, `check_statement`.
- File > New Database File, Save Copy As; shortcuts Ctrl+O, Ctrl+N, Ctrl+Shift+N, Ctrl+S, Ctrl+Shift+S.
- Shared active-database handle so the control port (14113) follows the database opened in the GUI.
- Tests: write safety (6), NLQ against a fake Ollama (6, plus 1 live test on demand), GUI file handling and NLQ (5), recent list (2), LLM helpers (3).

- PostgreSQL and Doltgres backend inside `DatabaseStore` (`postgres` 0.19 on a dedicated worker thread, since its blocking client cannot run inside a tokio runtime): introspection via `information_schema`, typed results over the text protocol, bound text parameters cast to real column types, `INSERT ... RETURNING` for new ids, statement compile check, Dolt detection, `dolt_gc()` for Vacuum on Doltgres. File > Connect to PostgreSQL / Doltgres; `--db postgres://...` for the CLI/MCP binary.
- Relational Canvas dialect output for Postgres (`json_agg`, `json_build_object`, `ILIKE`); NLQ asks the model for PostgreSQL on a server.
- Status reports `engine`, server version and `dolt_version`.
- Tests: dialect translation, Postgres helpers, and live end-to-end tests against Postgres 17 and Doltgres containers (store, command bus, canvas, GUI connect).

### Changed
- Vector features are described as hashed word vectors (lexical) instead of "semantic" or "dense embeddings"; command ids and MCP tool names are unchanged.
- `DatabaseStore::insert_params` returns `Option<i64>` for the new id.
- CLI/MCP binary: a `--db` that cannot be opened is now an error (exit 1) instead of silently falling back to an empty in-memory database.

## [0.7.0] - 2026-11-11

### Added
- **Universal Craft 8-Menu Bar & Help Suite Standard**:
  - Implemented the full Storytold Craft Application Menu Bar Standard (`CRAFT_MENU_BAR_STANDARD.md`) under Pattern 2 (Viewport-Centric Workstation).
  - Pinned `egui::Panel::top("top_menubar")` featuring the universal 8-menu structure:
    - **`File`**: New In-Memory Database (`Ctrl+N`), Open SQLite Database (`Ctrl+O`), Open Recent ▸ (with persistent list & clearing), Save Perspective Snapshot (`Ctrl+S`), Save Perspective As (`Ctrl+Shift+S`), Seed Presets ▸ (`Northwind`, `Ecommerce`, `Film`, `KPI`), Export Delivery Data ▸ (`DeckCraft`, `DesignCraft`, `WordCraft`, `GridCraft`), Close Perspective (`Ctrl+W`), Quit (`Ctrl+Q`).
    - **`Edit`**: Undo Cell Edit (`Ctrl+Z`), Redo Cell Edit (`Ctrl+Y`), Cut (`Ctrl+X`), Copy (`Ctrl+C`), Paste (`Ctrl+V`), Select All (`Ctrl+A`), Fields & Joins Palette (`Ctrl+K`), Preferences & Fences (`Ctrl+,`).
    - **`View`**: 10 direct workspace accelerators (`F2` Canvas, `F3` Tables, `F4` SQL Console, `F5` Schema ERD, `F6` RAG, `F7` Profiler, `F8` Doctor, `F9` Constructor, `F10` Exporter, `F11` Alerts & Watchdog), Canvas Density switcher (`Compact`, `Standard`, `Relaxed`), Live SQL Drawer toggle, Reset Column Widths, and dock visibility toggles (Navigation Rail, Quick Action Toolbar, Status Footer).
    - **`Insert`**: Sprout Reverse Relation (1:N Subtable), Sprout Forward Relation (N:1 Lookup), Inline Foreign Key Label (Compact Join), Add Aggregate Rollup (SUM/COUNT/AVG), Insert Document into Vector RAG, Synthesize Synthetic Table Data.
    - **`Modify`**: Fields & Joins Palette, Reorder Columns & Fields, Reset All Column Widths, Vacuum & Defragment SQLite Database, Diagnose & Auto-Repair Database.
    - **`Commands`**: Compile Canvas to SQLite JSON AST, Execute AI Natural Language Query (NLQ), Run Deduplication Analysis, Run AI Schema Advisor & Index Recommender, Compute Hybrid BM25 + Dense Vector Search, Evaluate Quiescent Table Mutation Churn, Check Disk & WAL Starvation Envelopes.
    - **`Window`**: Reset Panel Layout, direct workspace focus, and modular visibility toggles for Navigation Rail, Top Action Toolbar, Status Footer, and Live SQL Drawer.
    - **`Help`**: Mandatory 5-dialog transparency suite.
  - Implemented the complete 5-dialog modal Help suite with center anchoring and scrollable viewports:
    - `🔍 Command Palette` (`Ctrl+K` / `Ctrl+Shift+P`): Live searchable fuzzy query over all engine actions, navigation targets, seeds, and maintenance routines with instant one-click execution.
    - `⌨ Keyboard Shortcuts Cheat Sheet` (`F1` / `Ctrl+/`): Categorized table of global, workspace, canvas matrix, and cell editing hotkeys.
    - `📄 Project Files & Documentation`: Interactive document browser linking to `PRD.md`, `CFO_RELATIONAL_CANVAS.md`, `CTO_RESIDENT_WATCHDOG.md`, `TIERED_PLAN.md`, `TOOLS.md`, and `CRAFT_MENU_BAR_STANDARD.md`.
    - `📜 Licenses & Open Source Notices`: Pure Rust `#![forbid(unsafe_code)]` compliance, offline sovereignty guarantee, dual MIT/Apache-2.0 notice, and third-party crate attributions.
    - `ℹ About DatabaseCraft`: Application version, architecture overview, registered control port `14113` [Plane 2 Active], and ecosystem role.
  - Added Workstation Preferences dialog (`Ctrl+,`) with theme switcher, density controls, dock visibility flags, and security fence monitors.
  - Global hotkeys handler intercepting function keys (`F1`-`F11`), `Ctrl+K`, `Ctrl+Shift+P`, `Ctrl+,`, `Ctrl+Z`, `Ctrl+Y` with safe cell editing isolation.
- **Interactive Column Resizing & Pixel-Perfect 2D Grid Alignment**:
  - Implemented real-time drag divider handles (6px interactive hit zone) between column headers in Tier 2 with visual color highlights (emerald on hover, electric cyan while dragging).
  - Synchronized pixel-perfect widths enforced from Tier 2 column headers down to every data cell in the continuous spreadsheet matrix.
  - Double-clicking any column resize divider handle instantly auto-resets the column to density default width.
  - Added `CanvasColumn::width_px` and `CanvasInlinedLookup::width_px` preserving persistent layout geometries in the Canvas perspective AST.
  - Added top-bar quick action `⇲ Reset Widths` clearing manual overrides and restoring standard density metrics.
- **Drag-and-Drop Column Reordering (Ultorg-Style)**:
  - Column headers in Tier 2 support intuitive click-and-drag reordering with `egui::CursorIcon::Grabbing`.
  - Dynamic floating drag badge following the mouse pointer showing `⇄ Reordering Column: [NAME]`.
  - Target drop zone feedback with an animated 3px vertical sky-blue landing line indicating exact insertion placement (before or after target column).
  - Reordering immediately updates `CanvasSpec::columns`, reorders projections without table schema mutation, and triggers live AST recompilation.
  - Added `CanvasSpec::reorder_columns` and `reorder_slice` AST helper algorithms.
  - Enhanced Fields & Joins Palette (`Ctrl+K`) with `[▲]` / `[▼]` manual reordering controls alongside visual drag-and-drop.
- **In-Place Cell Editing & Multi-Step Undo/Redo Stack**:
  - Double-clicking any cell in the Canvas continuous matrix grid switches into an active `egui::TextEdit` input with `[✓ Commit]` (`Enter`) and `[✖ Cancel]` (`Esc`).
  - Atomic primary key write-back via `Command::UpdateCell` executing parameterized `UPDATE <table> SET <col> = ? WHERE <pk> = ?`.
  - Multi-step Undo (`Ctrl+Z`) and Redo (`Ctrl+Y`) stack integrated directly into the Canvas top toolbar and hotkeys.
  - Cell mutations automatically log to the quiescent `MutationTracker`, triggering the CTO Watchdog and emitting `NotificationCategory::MutationAudit` events on the generalized Craft Notification Bus.
  - Added CLI subcommand `update-cell` and MCP tool `db_update_cell`.
- **Compact Joins (Foreign Key Inlining)**:
  - Added `CanvasInlinedLookup` to `CanvasSpec` and `CanvasNestedRelation`.
  - Allows inlining referenced human-readable labels (e.g. `company_name` for `customer_id` in orders) as scalar subqueries without sprouting entire child/parent table column hierarchies.
  - Auto-suggests candidate human-readable display columns (`name`, `title`, `company_name`, `label`).
  - UI offers 1-click `+ 🏷️ Inline: <rel>` buttons in the Relations Bar, rendering inlined lookups in a dedicated Lilac Header Band with removal pills (`✖`).
  - Evaluates in sub-milliseconds with zero Cartesian row inflation.
- **Interactive Tri-State Column Header Sorting**:
  - Tri-state sorting (`ASC` -> `DESC` -> `None`) triggered by clicking column headers in the 2D Canvas Matrix.
  - Visual glyph indicators (`▲` for ascending, `▼` for descending) directly in column headers.
  - Recompiles the perspective AST and refetches data dynamically.
- **Automated Tests**:
  - Expanded test suite to 34 tests covering the Craft Menu Bar standard, modal help dialog transitions, command palette query filtering, dock panel toggles, interactive column resizing, drag-and-drop column reordering, AST column permutations, in-place cell editing, compact joins, primary key extraction, mutation auditing, and GUI undo/redo stacks.

## [0.6.0] - 2026-11-11

### Added
- **Relational Canvas AST & SQLite JSON Query Compiler (SIEUFERD / Ultorg Paradigm)**:
  - Implemented `crates/databasecraft-core/src/canvas.rs`: AST types `CanvasSpec`, `CanvasColumn`, `CanvasNestedRelation`, `CanvasAggregation`, `CanvasFilter`, `CanvasSort`.
  - Implemented `CanvasQueryCompiler` generating high-performance SQLite 3.38+ `json_group_array(json_object(...))` queries executing in sub-milliseconds with zero Cartesian join explosion.
  - Implemented bidirectional schema relationship resolver discovering forward ($N:1$) and reverse ($1:N$) foreign keys.
  - Added Command Bus variants `Command::CanvasQuery`, `Command::CanvasCompileSql`, and `Command::SchemaRelations`.
  - Added CLI subcommands `canvas-query`, `canvas-compile`, and `schema-relations`.
  - Added MCP tools `db_canvas_query`, `db_canvas_compile_sql`, and `db_schema_relations`.
- **Continuous Spanned Spreadsheet Matrix Grid (`egui 0.37`)**:
  - Transformed `ActiveTab::Canvas` in `databasecraft-app` from nested cards into a true 2D continuous matrix grid.
  - Multi-tier table ownership headers: Emerald root band (`🏛️ CUSTOMERS`), Navy subquery bands (`↳ ORDERS`), and Amber rollup bands (`∑ ROLLUPS`).
  - 1px hairline cell dividers (`#262A32`) with zebra striping (`#121418` / `#181B21`).
  - 1-click relation sprouting pills (`+ ⤹ Sprout (1:N)`, `+ 🔗 Sprout (N:1)`).
  - Contextual inline rollups (`SUM`, `COUNT`, `AVG`, `MIN`, `MAX`) calculated in parent headers without row duplication.
  - Visual density controller: `Compact` (22px row height), `Standard` (28px row height), and `Relaxed` (34px row height).
  - Global `🎛 Fields & Joins Palette` (`Ctrl+K`) and live `⚡ SQL Drawer`.
- **Smart Typographic Cell Auto-Formatter**:
  - Automatic currency formatting with thousand commas and dollar symbols (`$1,850.00`) in green monospace tabular digits.
  - Status pill badges with soft filled backgrounds and colored outlines (`[DELIVERED]`, `[SHIPPED]`, `[PROCESSING]`, `[PENDING]`, `[NG]`).
  - Tabular numeric alignment, quantity formatting, and monospace date pills.
- **Realistic Commercial Benchmark Dataset: Northwind Traders**:
  - Added `northwind` dataset with 3-tier connected entities: `customers -> orders -> order_items`.
  - Added top command bar one-click launcher `🚢 Seed: Northwind Traders`.
- **CTO Resident Watchdog & Generalized Craft Notification Bus**:
  - Implemented `crates/databasecraft-core/src/notifications.rs`: thread-safe bounded ring buffer with severity ratings (`info`, `warning`, `critical`, `disaster`).
  - Added `MutationTracker` tracking sliding 60-second mutation velocity on static tables (`employees`, `roles`, `categories`), flagging unexpected high-frequency churn.
  - Added proactive disk starvation detection for database file and WAL size envelopes with automated `VACUUM` suggestion.
  - Added commands `notifications.list`, `notifications.ack`, `watchdog.check`, `watchdog.rules`, `watchdog.record_mutation`.
  - Added CLI subcommands `notifications` and `watchdog`, plus MCP tools `db_notifications_list`, `db_notification_ack`, `db_watchdog_check`.
  - Added top-bar dynamic alert badge (`🔔 Alerts` / `🚨 X Alerts`) and 11th desktop workspace tab: `🚨 Alerts & Watchdog` with 3-column diagnostic metrics and 1-click remediation actions.
- **Comprehensive Executive Documentation**:
  - Created `docs/CFO_RELATIONAL_CANVAS.md`: 24/7 executive cockpit operational guide.
- **Test Suite**:
  - Expanded automated test suite from 17 to 27 tests (100% passing, 0 warnings, strict zero-panic `#![deny(clippy::unwrap_used)]`).

## [0.5.0] - 2026-11-01

### Added
- **In-Process Semantic Embeddings (`KBZ-002`)**:
  - Implemented pure-Rust deterministic subword character n-gram feature projection with unit L2 normalization (`generate_text_embedding`).
  - Zero external ONNX/C++ runtimes or cloud calls; runs in microseconds entirely offline.
  - Added Command Bus entries `rag.embed_text` (`CMD_RAG_EMBED`) and high-level `rag.semantic_search` (`CMD_RAG_ASK`) accepting natural language query text directly.
  - Added CLI subcommands `databasecraft-cli embed <text>` and `databasecraft-cli semantic-search <query>`.
  - Added MCP tools `db_rag_embed` and `db_semantic_search`.
- **Visual ERD Schema Inspector**:
  - Transformed the Schema workspace into an interactive visual card canvas displaying column types, `[PK]` badges, NOT NULL indicators, and directional foreign-key connector links (`↳ from → to(col)`).
- **Interactive Grid Filtering**:
  - Added instant case-insensitive text filtering in the Table Data Grid tab.
- **RAG & Semantic Retrieval Workbench UI**:
  - Added interactive semantic query executor displaying fused RRF and vector similarity scores alongside hit metadata.
- **Expanded Command Bus**:
  - Expanded the registered ArtCraft command catalog from 15 to 17 commands.

## [0.4.0] - 2026-11-01

### Added
- **Craft Two-Plane Live Control Architecture**:
  - **Plane 1 (In-Process Headless MCP)**: Default `databasecraft-cli mcp` operates as a stand-alone JSON-RPC stdio server over direct SQLite storage.
  - **Plane 2 (Live GUI Attachment via TCP)**: `databasecraft.exe` launches an asynchronous `tokio` TCP control listener on `127.0.0.1:14113`. `databasecraft-cli mcp --attach 14113` bridges external agent stdio into the live GUI runtime.
- **Craft Command Bus Registry & Introspection**:
  - Implemented `databasecraft-cli commands [--json]` displaying all 15 registered bus commands, IDs, human-readable labels, and operational descriptions.
  - Implemented `databasecraft-cli describe <command_id> [--json]` providing machine-readable parameter signatures and parameter type definitions.
- **Automated Regression & Parity Tests**:
  - Added `test_command_registry_and_describe` in `databasecraft-core` asserting signature integrity across all 15 commands.
  - Added `test_control_channel_tcp_loopback` in `databasecraft-app` asserting live JSON-RPC `initialize` and `tools/call` over loopback TCP sockets.
- **Network Stack Capabilities**:
  - Configured `tokio` with `net` and `io-util` features for clean async TCP transport.

## [0.3.0] - 2026-11-01

### Added
- **Full GPU-Accelerated Desktop UI (`databasecraft-app`)**:
  - Implemented 5-view native immediate-mode desktop canvas using `egui 0.37` and `eframe` running at 60-144 FPS with zero WebView2.
  - **Top Bar**: Live control port indicator (`Port 14113 [Ready]`), quick deterministic demo seed triggers (`Ecommerce`, `Film`, `KPI`), and global Dark/Light theme toggle.
  - **Table Data Grid**: Virtualized high-fps cell grid rendering records, columns, and data types directly from SQLite.
  - **SQL Query Console**: Interactive query editor with execution telemetry, error reporting, and pretty-printed results.
  - **Schema & ERD**: Complete relational schema and foreign-key relation inspector.
  - **RAG & Vector Workbench**: Interactive semantic retrieval and BM25 testing workbench.
  - **Cross-Craft Data Merge**: Dynamic merge payload generator and preview for DesignCraft, DeckCraft, WordCraft, GridCraft, and PdfCraft.
  - Retained instantaneous `--smoke` headless CI verification mode.

## [0.2.0] - 2026-11-01

### Added
- **Modern RAG & Vector Facility in `databasecraft-store`**:
  - Pure-Rust SIMD-friendly vector metrics: `cosine_similarity`, `dot_product`, and `l2_distance`.
  - Packed little-endian float vector serialization (`pack_vector`, `unpack_vector` with `as_chunks::<4>()`).
  - Dense vector table initialization and vector insertion (`init_vector_table`, `insert_vector`).
  - Vector similarity search (`search_vector`) with top-k truncation and metadata extraction.
  - SQLite **FTS5** sparse keyword indexing and BM25 search (`init_fts`, `search_fts`).
  - **Hybrid Search Engine** combining dense vector similarity with sparse BM25 matches using Reciprocal Rank Fusion (RRF, $k=60.0$).
- **Universal Command Bus RAG Commands**:
  - `Command::VectorInit { table, dimensions }`
  - `Command::VectorInsert { table, id, vector, metadata }`
  - `Command::VectorSearch { table, vector, metric, top_k }`
  - `Command::FtsInit { table, columns }`
  - `Command::FtsSearch { table, query, top_k }`
  - `Command::HybridSearch { vector_table, fts_table, query_text, query_vector, top_k }`
- **MCP RAG Tools (`databasecraft-cli mcp`)**:
  - `db_vector_search`: Query dense vector collections with configurable metrics.
  - `db_hybrid_search`: Unified semantic + keyword search over linked tables.
- **Unit & Oracle Tests**:
  - `test_vector_insert_and_cosine_search`: Verifies near-exact cosine retrieval.
  - `test_hybrid_rag_search`: Verifies RRF fusion across SQLite FTS5 and vector tables.
- **Documentation**:
  - Comprehensive `docs/PRD.md` (Product Requirements Document).
  - `docs/KIBITZ_INBOX.md` for asynchronous observer advice, critiques, and triage.
  - `docs/RAG_FACILITY.md` technical architecture guide.
  - `docs/CROSS_CRAFT_FLOWS.md` inter-app protocol specification.

---

## [0.1.0] - 2026-11-01

### Added
- **Workspace Scaffolding**: Pure-Rust virtual workspace (`Cargo.toml`) enforcing `clippy::deny(unwrap_used, expect_used, panic, unimplemented, todo)`.
- **L1 `databasecraft-store`**: Local-first relational storage engine on `rusqlite 0.40.2` (WAL mode, foreign keys ON, busy timeout).
- **L1 `databasecraft-core`**:
  - Schema definition models (`TableDef`, `ColumnDef`, `DataType`).
  - Hostile input fence (`validate_identifier`).
  - Universal Command Bus (`enum Command` and async `dispatch`).
  - Deterministic demo datasets (`ecommerce`, `film_production`, `executive_kpis`).
  - Cross-craft export transforms for **DesignCraft** (data merge), **DeckCraft** (slides), **WordCraft** (mail-merge), **GridCraft** (CSV), and **PdfCraft** (ledger tables).
- **L2 `databasecraft-mcp`**:
  - CLI binary (`databasecraft-cli`) with subcommands `status`, `query`, `schema-inspect`, `record-insert`, `export-merge`, `seed-demo`, and `mcp`.
  - Line-delimited MCP `2026-07-28` stdio server with strict pure JSON-RPC on `stdout` and diagnostic logs on `stderr`.
- **L3 `databasecraft-app`**:
  - Native desktop shell calling `core::dispatch` in-process with zero WebView2.
  - `--smoke` headless verification flag for rapid CI testing.
  - In-process parity unit test (`test_in_process_gui_parity`).
- **Fleet Registration**:
  - Control port **`14113`** registered in `mcp-central-docs/operations/WEBAPP_PORTS.md`.
  - Multi-app Flows 13, 14, and 15 registered in `mcp-central-docs/patterns/CRAFT_MULTI_APP_FLOWS.md`.
