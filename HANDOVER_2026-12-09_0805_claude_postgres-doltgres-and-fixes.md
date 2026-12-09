---
created: 2026-12-09T08:05:00+01:00
agent: claude
model: claude-opus-5-5
status: ready-for-review
tags: [databasecraft, rust, postgres, doltgres, nlq, handover]
pinned_head: d144866
pinned_dirty: 0
---

# Handover: fixes, NLQ via Ollama, Postgres and Doltgres backend

## What's happening right now

DatabaseCraft went from "lots of promise, little implemented" to working on real databases in
one session (2026-12-09): fake File menu replaced, write paths parameterized, NLQ through a local
Ollama model, and a PostgreSQL / Doltgres backend inside `DatabaseStore`. Everything is committed
and pushed to `main`; the work is ready for review by Sandra in the GUI.

## Last concrete action

- Commits on `main` (oldest first): `9ad9281` plan reality check, `2f458ed` `f4a1189` em dashes,
  `cb8ba3e` bound parameters + lossless salvage, `5e624c1` real File menu, `156a940` NLQ via
  Ollama, `aa9ffb0` NLQ tests and docs, `7f2a4c6` TOOLS.md, `8bb4f8e` Postgres/Doltgres backend,
  `d144866` GUI connect dialog + CLI `--db postgres://` + docs.
- Verified on Goliath: `cargo test --workspace` 67 passed; live tests passed:
  `cargo test -p databasecraft-core --test postgres_tests -- --ignored --test-threads=1`
  (Postgres 17 and Doltgres), the GUI connect test in `databasecraft-app`, and
  `--ignored live_ollama` (qwen2.5-coder:32b-instruct-q3_K_L). `cargo clippy --workspace
  --all-targets`: no code warnings. `--smoke` OK.

## Next step

Tier 5.3 in `docs/TIERED_PLAN.md`: the Dolt History workspace (commit log via `dolt_log`, diff
between commits via `dolt_diff_<table>`, per-cell blame, table as of a commit), shown only when
`Status.engine.dolt_version` is set. Develop against the running Doltgres test container.

## Blockers

None.

## Open items from earlier handovers

From `HANDOVER_2026-11-11_1458_unknown_legacy-handover.md`:

- Its section 1 lists File > Open / New / Open Recent / Save Perspective as done. They were
  status-line stubs; fixed in `5e624c1`.
- "DuckDB / Parquet connectors": still open (plan 5.4).
- "Cross-craft direct export workflows over plane 2": still open, not touched.
- "Advanced filtering and formula expressions": still open, not touched.
- Its "no WebView2, no unsafe/panic, no Cartesian joins, no hardcoded ports" rules still hold and
  were followed.

## Context the next agent needs

- **Backend switch, not a trait.** `DatabaseStore` holds `enum Backend { Sqlite, Postgres }`.
  Server-capable methods branch at the top (`if let Some(p) = self.postgres()`). SQLite-only
  features go through `self.sqlite()?` or `self.sqlite_only("feature")?` and return
  `StoreError::Unsupported`. Any new store method that issues SQLite-specific SQL through
  `execute`/`query` must call `sqlite_only` first, or it will run that SQL on the server (the
  vector store tried to create BLOB tables in Postgres before this guard existed).
- **Postgres client on a worker thread** (`crates/databasecraft-store/src/pg.rs`): the blocking
  `postgres` client panics inside a tokio runtime, and all dispatch runs inside one. Jobs are
  closures sent over a channel.
- **Parameters on Postgres** are sent as text and cast to the column's real type
  (`($1::text)::"schema"."type"`), after `?N` -> `$N` translation outside literals. Query results
  are typed from `prepare()` but read with `simple_query()` (text protocol), so any column type
  displays. NUMERIC becomes f64 in JSON (precision loss beyond f64).
- **Canvas on Postgres** is SQLite output rewritten by `canvas::sqlite_to_postgres` (JSON calls,
  `LIKE` -> `ILIKE`, never inside string literals). Fine for Postgres; replace with real
  per-dialect emitters before DuckDB or MySQL.
- **Doltgres quirks:** no `lastval()` (ids come from `INSERT ... RETURNING pk`), no `VACUUM`
  (Vacuum runs `dolt_gc()`), multi-statement scripts work via `batch_execute`.
- **NLQ:** `DATABASECRAFT_OLLAMA_URL`, `DATABASECRAFT_NLQ_MODEL`, `DATABASECRAFT_NLQ_ENGINE`
  (`auto`/`llm`/`keyword`). Auto-pick never chooses `:cloud` or embedding models. SQL is compiled
  by the database, never executed by NLQ; writes need a checkbox in the GUI. First call can take
  ~90 s while Ollama loads the model.
- **Vectors are lexical** (FNV-hashed words), now labelled so. Tool names like
  `db_semantic_search` were kept for compatibility. Real embeddings via Ollama
  `nomic-embed-text` are an open plan item.
- **Test containers running on Goliath:** `dbcraft-test-pg` (127.0.0.1:11265) and
  `dbcraft-test-doltgres` (127.0.0.1:11266), user `admin`, password `admin` (mock credentials),
  database `shop`. Ports registered in `mcp-central-docs/operations/WEBAPP_PORTS.md`. Live tests
  read `DATABASECRAFT_TEST_PG_URL` / `DATABASECRAFT_TEST_DOLTGRES_URL`, e.g.
  `postgres://admin:admin@127.0.0.1:11265/shop`. Tests fail loudly when the URL is missing.
- **Things that look wrong but are not:** the recent-files list starts empty (it used to show four
  invented names); saved perspectives list is empty on a server (DatabaseCraft does not create
  tables in someone's server database); `VACUUM` succeeds on Postgres.
- **Not done:** TLS for server connections, saved connections (passwords are never stored),
  splitting the 6.5k-line `gui.rs`, canvas filter values still inlined as escaped literals,
  pre-existing cargo "unused dependency" warnings (uuid in core, chrono in store).
