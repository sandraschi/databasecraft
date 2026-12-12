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
