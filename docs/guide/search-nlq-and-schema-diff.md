# Full-text search, Natural Language SQL and Schema Diff

## Search Tables (full-text search)

Open **Search Tables** from the sidebar to find rows containing all typed words across every table or a single table (supports `*` prefix matching):
- Works on any SQLite or PostgreSQL table immediately without setup.
- On SQLite tables, click **Index for faster search** (`databasecraft-cli text-index --table <name>`) to build a trigger-maintained **FTS5** index with BM25 ranking, snippets and accent folding (`muller` matches `Müller`). Click **Remove index** anytime to drop it.

## Natural Language to SQL (local Ollama)

Ask a question in plain language in the SQL/NLQ console:
- A local Ollama model translates your question into one SQLite statement; SQLite compiles it without executing it first and reports whether it is read-only.
- **Write protection**: any statement that changes data requires explicit confirmation in the GUI.
- **Transparent fallback**: if no local model is reachable (`DATABASECRAFT_OLLAMA_URL`, default `http://127.0.0.1:11434`), `auto` mode falls back to a clearly labelled keyword matcher. Cloud models are never chosen automatically.

## CSV export and Schema Diff

- **Export CSV**: click **Export CSV...** in the SQL console (`F4`) or choose **File -> Export -> Export Query Result as CSV** to write RFC 4180 CSV with CRLF and UTF-8 BOM (so Excel displays umlauts cleanly).
- **Schema Diff (`F12`)**: click **Compare with another database** to diff tables, column types, `NOT NULL`, defaults, primary keys, foreign keys and SQLite indexes against another file, saved connection or `postgres://` URL (read-only). CLI: `databasecraft-cli diff --db1 a.dbcraft --db2 b.dbcraft`.
