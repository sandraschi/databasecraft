# DatabaseCraft - Tiered Execution Plan

**Parent Standard:** [`RUST_ARTCRAFT_STANDARD.md`](../../mcp-central-docs/standards/RUST_ARTCRAFT_STANDARD.md)  
**Menu Bar Standard:** [`CRAFT_MENU_BAR_STANDARD.md`](../../mcp-central-docs/standards/rust-artcraft/CRAFT_MENU_BAR_STANDARD.md)  
**Architecture Model:** 4-Tier ArtCraft Incremental Delivery  
**Status:** Active  

---

## Architecture Flow

```
Tier 1: Core Engine ──> Tier 2: MCP / CLI ──> Tier 3: Desktop UI ──> Tier 4: Menu Bar, Help & Packaging
(databasecraft-core)   (databasecraft-mcp)   (databasecraft-app)   (Hardened Workstation)
```

---

## Tier Specifications

### Tier 1 - Core Relational Engine & Storage (`databasecraft-core`, `databasecraft-store`)
- [x] Embedded SQLite engine with WAL mode, foreign keys, and busy timeout.
- [x] Universal `Command::dispatch` execution bus.
- [x] Hostile input sanitization fences (`validate_identifier`).
- [x] Deterministic seed datasets (`ecommerce`, `film`, `kpi`).
- [x] Dense vector math (Cosine, DotProduct, L2) and SQLite FTS5 BM25 hybrid RAG.
- [x] Non-1NF Relational Perspective AST compiler (`json_group_array`).
- [x] Bidirectional Foreign Key relation sprouting engine.
- [x] `#![forbid(unsafe_code)]` and zero-panic clippy lints.

### Tier 2 - Headless Driver & FastMCP (`databasecraft-mcp`)
- [x] Single CLI binary `databasecraft-cli` with `--json` output.
- [x] FastMCP stdio server communicating over JSON-RPC 2.0.
- [x] Complete tool catalog mirroring `Command::dispatch` operations.
- [x] Cross-craft export payloads (DesignCraft, DeckCraft, WordCraft, GridCraft, PdfCraft).
- [x] Headless `--smoke` verification without window initialization.

### Tier 3 - Desktop Workstation UI (`databasecraft-app`)
- [x] Immediate-mode `egui` 0.37 / `wgpu` GPU rendering at 60–144 FPS.
- [x] 11 integrated workspaces: Table Grid, Relational Canvas, SQL & NLQ Console, Schema ERD, RAG & Vectors, Alerts & Watchdog, etc.
- [x] Continuous spanned spreadsheet matrix with smart typographic cell formatters.
- [x] Double-click atomic in-place cell editing with multi-step Undo/Redo.
- [x] 24/7 Executive CFO Cockpit and CTO Quiescence Watchdog.

### Tier 4 - Craft Menu Bar Standard, Help Suite & Hardened Verification
- [x] Universal 8-menu bar (`File`, `Edit`, `View`, `Insert`, `Modify`, `Commands`, `Window`, `Help`) with `switch_on_hover`.
- [x] Mandatory 5-dialog Help suite (`Command Palette...`, `Keyboard Shortcuts...`, `Project Files & Docs...`, `Licenses & Notices...`, `About DatabaseCraft`).
- [x] Fleet UI/UX Pattern 2 adherence: viewport-centric navigation, top button row mapped to View toggles, panel visibility managed via `View` / `Window`.
- [x] Tofu Guard verification (100% font glyph coverage, zero tofu placeholder boxes).
- [x] Headless `--smoke` parity validation.
- [x] Standalone release binary packaging and NSIS installer.

---

## Reality check (2026-12-09, Claude Opus 5.5)

The ticks above were written by earlier agents and overstate what exists. Spot check of the code on 2026-12-09 (about 18k lines in 15 files):

- **No way to open an existing database from the GUI.** No file dialog crate; the "recent databases" list is the four seed files (`ecommerce.db`, `northwind.db`, `film.db`, `kpi.db`). A user database only via the `--db` CLI argument. For a "database studio" this is the first gap to close.
- **"SQL & NLQ Console" has no language model.** `ai.rs::nl_to_sql` is keyword/pattern matching (`extract_number_after`, `extract_word_after`). No LLM client anywhere in the workspace.
- **"RAG & Vectors" uses hash pseudo-embeddings.** `generate_text_embedding` is 128-dim FNV-1a bag-of-words hashing (`databasecraft-store/src/vector.rs`). Fine as a lexical fallback; not semantic, so `semantic_dedupe` is a misnomer.
- **`Command::RecordInsert` builds SQL literals by string formatting** with manual quote escaping (`databasecraft-core/src/lib.rs` around line 296) instead of bound parameters, although the store layer already uses `?N` placeholders elsewhere. Switch to bound parameters.
- **SQLite only.** The canvas compiler (`canvas.rs`) emits SQLite JSON functions (`json_group_array`, `json_object`). The Storytold beta pitch ("Visual SQLite/Postgres/DuckDB studio", `docs/STORYTOLD_BETA_TODO.md`) promises engines that do not exist yet.
- `gui.rs` is a single 6.5k-line file.

Tier 5 below starts from this baseline. Rule for every item: tested against a real database file or server, not seed data alone; no box ticked without a test that would fail if the feature were missing.

## Tier 5 - Real databases, more engines, version history (planned)

Background: `mcp-central-docs/research/2026-12-08-dolt-doltlite-evaluation.md` (Dolt family) and the 2026-12-09 decision: support the Dolt family, but via Postgres first, MySQL/Dolt only on demand. Estimates are AI-assisted working days.

### 5.0 Foundations (2-3 days)
- [x] File > Open / Open Recent for any existing `.sqlite` / `.db` / `.dbcraft` file (native dialog, e.g. `rfd` crate), real recent-files list persisted per user, no hardcoded paths. (2026-12-09: plus New Database File, Save Copy As, control port follows the GUI. Tests: `test_open_database_file_switches_everything`, `test_open_non_database_fails_and_keeps_current`, `test_open_existing_keeps_journal_mode`, `test_save_copy_as_roundtrip`.)
- [x] Bound parameters in `RecordInsert` and every other write path; test with quotes, NULLs, unicode, BLOBs. (2026-12-09: `tests/write_safety_tests.rs`; also fixed BLOB loss in salvage and the synthetic-insert false green.) Remaining literal: the canvas compiler still inlines filter values as escaped SQL literals; move it to bound parameters together with the 5.1 dialect layer.
- [x] Honest labels in UI and README: "keyword NLQ" until a model is wired, "lexical vectors" until real embeddings exist. (2026-12-09)
- [x] Optional: real NLQ through a local model (Ollama) or the fleet's model routing, with generated SQL shown and requiring confirmation before running writes. (2026-12-09: `llm.rs`, `tests/nlq_llm_tests.rs`; live test passed with `qwen2.5-coder:32b-instruct-q3_K_L`.)
- [ ] Real semantic embeddings via Ollama (`nomic-embed-text` is installed on Goliath) as an option next to the hashed word vectors; needs a vector-table dimension migration.
- [ ] Split `gui.rs` by workspace.

### 5.1 Engine abstraction (2 days)
- [ ] `Engine` / `Dialect` trait under the canvas compiler: identifier quoting, JSON aggregation (`json_group_array`/`json_object` for SQLite, `json_agg`/`json_build_object` for Postgres, `list`/`struct_pack` or JSON for DuckDB, `JSON_ARRAYAGG`/`JSON_OBJECT` for MySQL), schema introspection, limits/paging. (2026-12-09, partial: `SqlDialect` enum on `DatabaseStore`; the compiler still emits SQLite and `canvas::sqlite_to_postgres` rewrites its own JSON calls and `LIKE` outside string literals. Good enough for Postgres; replace with real per-dialect emitters before DuckDB/MySQL. Filter values are still inlined as escaped literals.)
- [x] SQLite stays the reference implementation; canvas tests run per dialect. (Postgres canvas covered by the live end-to-end tests.)

### 5.2 Postgres connector (3-4 days)
- [x] Connect via URL (crates.io pick at implementation time: `tokio-postgres` / `postgres` or `sqlx`); credentials in the OS keychain, never in config files. (2026-12-09: `postgres` 0.19 on a worker thread; URL or key=value; GUI dialog with masked password that is never stored. OS keychain not done: nothing is persisted at all yet. No TLS yet.)
- [x] Schema introspection (information_schema / pg_catalog), FK sprouting, canvas queries, in-place edit with primary-key write-back. (information_schema only, current schema only.)
- [x] Integration tests against a throwaway Postgres in Docker on Goliath. (`tests/postgres_tests.rs`, container `dbcraft-test-pg` on registered port 11265.)
- [x] Doltgres works through this connector (Postgres wire protocol); smoke test against `dolthub/doltgresql` container. (Full end-to-end test passes on `dbcraft-test-doltgres`, port 11266; Doltgres lacks `lastval()` and `VACUUM`, handled via `RETURNING` and `dolt_gc()`.)
- [x] TLS connections and saved connections without passwords. (2026-12-23: `postgres-native-tls`, libpq `sslmode` incl. `verify-full` and `sslrootcert` in `pg_conn.rs`; live test `postgres_tls_modes`. OS keychain still open.)

### 5.2b Access import: get your data out of `.mdb` / `.accdb` (planned 2026-12-09, built 2026-12-23)

Decision 2026-12-09: DatabaseCraft imports from Microsoft Access, it does not become an Access clone. Access is still shipped and supported by Microsoft but in maintenance mode, and the installed base (departmental tools with forms, reports and VBA over a shared `.accdb`) is stuck on it. An import path gives those users a way out and costs little; rebuilding forms, reports and a VBA runtime would swallow the app. Scheduled before 5.3 because it needs only a reader crate.

- [x] File > Import Access Database: read `.mdb` / `.accdb` with the `jetdb` crate (crates.io; pure Rust, no ODBC or C dependencies, read-only, documented for Jet3 / Access 97 through ACE17 / Access 2019). Re-check version, licence and maintenance state on crates.io at implementation time. The source file is opened read-only and never modified.
- [ ] Postgres as import target. Not built.
- [x] Import tables, column types, primary keys, indexes and relationships into a new SQLite file, so the Relational Canvas and Schema ERD show the Access relationships straight away.
- [x] Type mapping with tests per type: Text, Memo, Byte/Integer/Long, Single/Double, Currency, Date/Time, Yes/No, GUID, OLE Object (as BLOB). Import report lists every column or table that was converted lossily or skipped. Attachment fields, multi-value fields and calculated columns are tested on files written by the Office 16 engine.
- [x] Linked tables (split front end / back end, ODBC links): report the link target instead of failing. (ODBC links: only the password removal is tested.)
- [ ] Linked tables: offer to import the back-end file if it is reachable.
- [x] Password-protected files: prompt for the password, never store it.
- [x] Saved queries: show the recovered Access SQL read-only (in the import report window, stored in the new file). No automatic translation promise; Access SQL differs from SQLite and Postgres (`IIf`, `Nz`, `#date#` literals, `*` wildcards, crosstab queries).
- [x] VBA modules: show extracted source read-only in the same window so the person migrating can see which logic has to be ported. No execution.
- [x] Tests against `.mdb` (Jet4) and `.accdb` files written by Access itself; every value compared with what Access reads back.
- [ ] Tests against the Northwind sample and Access 97 (Jet3) files.
- [x] CLI and MCP parity: `databasecraft-cli import-access <file> --to <target>` and the matching tool, with the import report as JSON.

Non-goals: writing `.mdb` / `.accdb`, Access forms, reports and macros, a VBA interpreter. A VBA runtime would be useful across the office crafts (GridCraft above all, for Excel VBA "apps") but is a project for a larger team, not for this repo.

### 5.3 Dolt family detection and History workspace (3 days)
- [x] On connect, probe `SELECT dolt_version()`; only then show the History workspace. (Probe done 2026-12-09: Status reports `engine: doltgres` and `dolt_version`; workspace built 2026-12-23.)
- [x] History workspace: commit log (`dolt_log`), diff between two commits or branches (`dolt_diff_<table>`), per-cell blame, table "as of" a commit or date, branch switcher.
- [x] Watchdog integration (commits of the last 24 hours): unexpected mutations on quiescent tables shown with the commit and author that made them.
- [x] Commits from the UI only after explicit confirmation; MCP and CLI only read the history.
- [ ] Merges from the UI, with confirmation.
- [ ] Read-only by default on Dolt targets.

### 5.4 DuckDB (2 days)
- [ ] `duckdb` crate, file-based; analytics perspectives over Parquet/CSV via DuckDB.

### 5.5 MySQL / Dolt (on demand only)
- [ ] MySQL connector and dialect; Dolt then works the same way as Doltgres in 5.3. Not scheduled until someone needs it.

### 5.6 DoltLite (blocked)
- [ ] Same SQLite dialect, so it would give the History workspace on local files almost for free. Blocked: the `doltlite` Rust crate does not build on Windows (MSVC zlib) as of 2026-12-08. Revisit at the fleet-wide Dolt re-check on 2027-03-08.
