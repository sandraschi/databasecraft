# DatabaseCraft - Known gaps

Dated, specific, and removed only when the item is fixed and tested.
Last reviewed: 2026-12-23.

## Open gaps (2026-12-12)

- **TLS is not tested on Doltgres.** Every `sslmode` is tested against PostgreSQL 16
  (with and without TLS), none against a Doltgres server since TLS was added. Client
  certificates (`sslcert` / `sslkey`) are not supported.
- **Saved server entries still ask for the password.** Connections (File >
  Saved Connections) keeps files and servers by name, but never a password, so
  opening a server re-asks and Check only reaches servers that allow a login
  without one. OS keychain storage is not done (Tier 5.2). Checks run one after
  another on the UI thread; an unreachable server holds it up to 5 s.
- **Server targets lack SQLite-only features.** On Postgres/Doltgres there is no
  vector store, FTS5 search, data profiler, doctor/repair, salvage, CSV/JSON
  import, or saved perspectives. The UI says so instead of failing oddly, but
  the features are genuinely missing there (Tier 5.2).
- **Canvas filter values are inlined, not bound.** All write paths use bound
  parameters since 2026-12-09, but the canvas compiler still inlines filter
  values as escaped SQL literals. Moving them to bound parameters is queued
  with the 5.1 per-dialect emitter work.
- **Canvas has one emitter plus a rewrite.** `canvas.rs` emits SQLite JSON
  calls and `canvas::sqlite_to_postgres` rewrites them outside string literals.
  Good enough for Postgres; DuckDB and MySQL need real per-dialect emitters
  (Tier 5.1, 5.4, 5.5).
- **NUMERIC loses precision beyond f64.** Server results are read over the text
  protocol and NUMERIC columns become f64 in JSON output (Tier 5.2).
- **Vectors are lexical, not semantic.** Hashed word vectors plus FTS5 BM25;
  "similar" means shared words, not shared meaning. Real embeddings via Ollama
  `nomic-embed-text` need a vector-table dimension migration (Tier 5.0).
- **History on Doltgres (Tier 5.3), what is open.** No merging, no creating or
  deleting of branches, no undo of a commit. Doltgres targets are not read-only
  by default as the plan wants: edits go to the uncommitted state, as with any
  SQL client. Tables outside the `public` schema are not covered. Rows of a table
  without a primary key cannot be followed. Tested on Doltgres 1.6.0 with small
  tables, not with long histories. The branch choice belongs to the connection:
  after reconnecting it is the server's default again.
- **DuckDB and MySQL/Dolt are planned, not built.**
  DuckDB analytics (5.4) and MySQL/Dolt on demand (5.5) have no code yet.
- **Access import (Tier 5.2b), what is open.** Target is a new SQLite file
  only, not Postgres. Not tested: Access 97 files, the Northwind sample,
  `.mdb` files with a password (Jet does not encrypt them; the reader ignores
  the password). Linked back-end files are named in the report, not imported
  along. The issue texts in the report are English only. Saved queries, VBA,
  forms, reports, macros and validation rules are not converted.
- **Desktop click automation (2026-12-20).** Clicks injected by the
  computer-use tool did not register while keys did. A headless test
  (`test_mouse_clicks_reach_menus_and_sidebar`) feeds real pointer events
  and passes, so the app handles the mouse; the miss is in the injection.
- **Chat answers, never acts (v1).** The dock is pure Q&A over the bundled
  skill and the live status; native tool calling with confirm cards is planned.
  Writes still go through the NLQ console with human confirmation.

## History notes (not app gaps, kept so nobody re-investigates)

- Releases v0.6.0 and v0.7.0 were documented in CHANGELOG.md but never tagged
  or published on GitHub; v0.8.0 (2026-12-12) is the first published release
  since v0.5.0 and ships all of it.
