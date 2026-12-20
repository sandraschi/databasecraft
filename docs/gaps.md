# DatabaseCraft - Known gaps

Dated, specific, and removed only when the item is fixed and tested.
Last reviewed: 2026-12-20.

## Open gaps (2026-12-12)

- **No TLS for server connections.** PostgreSQL and Doltgres work over plain TCP
  only. There is no `postgres-native-tls` or rustls option yet (Tier 5.2).
- **No saved connections.** The GUI connect dialog masks the password and never
  stores it, which means every reconnect retypes the URL. OS keychain storage
  is not done (Tier 5.2).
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
- **Dolt History workspace is not built.** Connect probes `dolt_version()` and
  Status reports it, but there is no commit log, diff, blame, as-of view, or
  branch switcher yet (Tier 5.3).
- **DuckDB, MySQL/Dolt, and Access import are planned, not built.**
  DuckDB analytics (5.4), MySQL/Dolt on demand (5.5), and `.mdb`/`.accdb`
  import (5.2b) have no code yet.
- **View bodies are not translated yet (2026-12-20).** Menus, navigation,
  status bar, Settings and the shell chrome follow the chosen language. The
  text inside the Dashboard, Canvas, Table Data, SQL console, Schema, AI, RAG,
  Profiler, Doctor, Constructor, Export and Alerts views and the chat dock is
  still English literals. Wrap them in `tl!` and add catalog rows view by view.
- **Shell chrome is German or English only.** craft-biz-ui v0.3.6 draws its
  own menus (File, Edit, View, Window, Help) in de or en; in fr/es/ja/ko/zh
  those stay English while DatabaseCraft's own menus are translated.
- **Large source files.** `gui/view_canvas.rs` (about 1.8k lines) and `gui.rs`
  (about 2.4k lines) are over the 600-line target; split further.
- **Mouse input not verified by automation (2026-12-20).** Keyboard (F-keys)
  works under computer-use automation, clicks did not register in that run.
  Not reproduced by hand; check with a real mouse before release.
- **Chat answers, never acts (v1).** The dock is pure Q&A over the bundled
  skill and the live status; native tool calling with confirm cards is planned.
  Writes still go through the NLQ console with human confirmation.

## History notes (not app gaps, kept so nobody re-investigates)

- Releases v0.6.0 and v0.7.0 were documented in CHANGELOG.md but never tagged
  or published on GitHub; v0.8.0 (2026-12-12) is the first published release
  since v0.5.0 and ships all of it.
