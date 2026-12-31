## [0.9.1] - 2026-12-31

- Added task-oriented 7-chapter User Guide (`docs/guide/`), `Help -> User Guide...` menu item, and rebuilt offline PDF/EPUB 3 Owner's Manual (`docs/booklet/`).

## [0.9.0] - 2026-12-29

### Update if you edit data with 0.8.0

- **Data loss fixed:** editing a cell in a table with a two-part key changed every row that shared the first part.
- **Data loss fixed:** with the key column hidden, an edit could change another record.
- **Security:** the live control port ran any SQL for anyone who could reach it. It is now closed unless you start the window with `--control PORT`, and clients must send a token.
- Edits and CSV import no longer turn text such as "007" or "+43..." into numbers.
- Salvage reported HEALTHY after losing tables. It now copies everything it can, lists what it could not copy, and then says INCOMPLETE.
- 0.8.0 did not start on a PC without the Visual C++ runtime. The runtime is now built in, and no console window opens beside the app.

### New

- Microsoft Access import (`.mdb`, `.accdb`, also password-protected `.accdb`) into a new SQLite file, with a report of everything changed or skipped.
- Version history for Doltgres servers: commits, changes between two versions, who last changed each cell, tables as of a date.
- Search across all existing tables.
- Compare the schema of two databases.
- Saved connections (never with passwords), TLS for PostgreSQL and Doltgres, CSV export of query results.
- Transactions and batch insert for the command line and MCP.
- Seven languages: English, German, French, Spanish, Japanese, Korean, Chinese, including the user guide. The translations are by machine and unreviewed.
- New window frame shared with the other craft apps: menu bar, sidebar or button bar, skins, command palette, Help.
- Doctor explains its findings in plain words and asks before it deletes rows.
- The Alerts scan measures database size, write-ahead log, free disk space and changes per table.

### Changes that can affect scripts

- `databasecraft-cli diff --db1 --db2`: the JSON output has a new shape (`diff.tables_only_left` etc.), and a missing file is an error.
- Programs that used the control port must be started and connected as described in `docs/CROSS_CRAFT_FLOWS.md`. `databasecraft-cli mcp --attach` does it by itself.

### Known limits

- The files are not signed, so Windows SmartScreen may warn at the first start.
- The setup asks you to close AI clients that run `databasecraft-cli.exe`.
- Settings shows one limit of 10 changes for all tables; the real limits run from 1 to 10 depending on the table.
- If an Alerts scan fails, the status line can still say it completed with nominal health.

The full list is in `CHANGELOG.md`.

---

Notes of the previous release:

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
