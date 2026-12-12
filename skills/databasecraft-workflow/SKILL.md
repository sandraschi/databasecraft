---
name: databasecraft-workflow
description: Ask and shape DatabaseCraft relational data, perspectives, and exports.
---

# DatabaseCraft workflow

Use this skill when the user works with DatabaseCraft: a local-first
relational database and perspective engine (SQLite files plus optional
PostgreSQL/Doltgres servers) behind one typed command bus.

## Everyday flows

1. **Orient.** Call `db_status` first: it reports the engine
   (`sqlite`, `postgres`, `doltgres`), the open database, and table count.
2. **Inspect.** `db_schema_inspect` for tables and columns,
   `db_schema_relations` for forward (N:1) and reverse (1:N) foreign keys.
3. **Read.** `db_query` with SELECT for ad-hoc rows. `db_canvas_query` for a
   nested perspective (parent rows with child tables inline, no row
   duplication); `db_canvas_compile_sql` shows the SQL it will run.
4. **Ask in words.** `db_nlq` turns one question into one statement. The
   result says which engine answered (`llm` or `keyword`) and whether the
   statement writes data. A statement that writes is never executed by `db_nlq`;
   run it through `db_query` only after the human confirms.
5. **Change data.** `db_record_insert` for one JSON row, `db_update_cell` for
   one primary-keyed cell. Both use bound parameters. For generated rows use
   `db_generate_synthetic` with `insert: false` first, show the preview, then
   insert only what the human approves.
6. **Ship it out.** `db_export_merge` formats rows for designcraft, deckcraft,
   wordcraft, gridcraft, or pdfcraft. `db_export_datasette` writes a clean
   SQLite snapshot plus Datasette metadata.
7. **Stay healthy.** `db_watchdog_check` for quiescence and disk envelopes,
   `db_notifications_list` and `db_notification_ack` for the alert queue,
   `db_diagnose` before `db_repair`, `db_backup` before anything risky,
   `db_vacuum` for routine defragmentation (runs `dolt_gc()` on Doltgres).

## Search

Vectors are lexical hashed words, not model embeddings: `db_rag_embed` makes
them, `db_vector_search` compares them, `db_semantic_search` runs the text
end to end, and `db_hybrid_search` fuses vectors with FTS5 BM25.
`db_semantic_dedupe` finds near-duplicates by word overlap, and
`db_schema_advisor` suggests missing indexes and FTS5 candidates.

## Safety rules

- Writes need a human yes. Demo datasets come from `db_seed_demo`
  (`ecommerce`, `film`, `kpi`); `db_construct` builds turnkey schemas from
  `db_list_blueprints`.
- On PostgreSQL/Doltgres there are no vectors, FTS5 search, profiler,
  doctor, repair, salvage, CSV/JSON import, or saved perspectives. Say so
  instead of calling them there.
- Never invent table or column names. Inspect first, then quote identifiers.
- Connection strings and passwords are never written to disk by these tools.
