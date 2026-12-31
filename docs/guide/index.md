# DatabaseCraft User Guide

Welcome to DatabaseCraft, a pure-Rust relational database studio, Non-1NF Relational Canvas and cross-craft data-merge platform. Inspect parent rows with nested child tables in one continuous spreadsheet without Cartesian row duplication, query SQLite or PostgreSQL/Doltgres, import Microsoft Access databases, and publish verified payloads straight to DesignCraft, DeckCraft, WordCraft, GridCraft or PdfCraft.

![DatabaseCraft Relational Canvas showing nested hierarchical tables](../screenshots/01_databasecraft_canvas.png)

## Start here

1. [Getting started](getting-started.md): install DatabaseCraft, open your own SQLite file or seed a demo dataset, and explore the Dashboard and 11 skins.
2. [Relational Canvas and in-place editing](relational-canvas-and-editing.md): 1-click relation sprouting, compact joins, inline `SUM`/`COUNT`/`AVG` rollups, column resizing/sorting and multi-step Undo/Redo.

## Queries, servers and imports

3. [Full-text search, Natural Language SQL and Schema Diff](search-nlq-and-schema-diff.md): Search Tables with FTS5 indexing, local Ollama NLQ with write confirmation, CSV export and read-only schema comparison.
4. [PostgreSQL, Doltgres version history and Access import](postgres-doltgres-and-access.md): TLS server connections, Saved Connections, Doltgres commit/row history and `.mdb`/`.accdb` migration.
5. [Cross-craft publishing and CTO Watchdog](cross-craft-export-and-watchdog.md): DesignCraft/DeckCraft/WordCraft/GridCraft/PdfCraft merge payloads, Turnkey Domain Constructor and quiescent-table monitoring.

## Automation and help

6. [Working headless, CLI, MCP and shortcuts](working-headless-and-troubleshooting.md): `databasecraft-cli` batch transactions, MCP stdio server (`:14113`), SQLite vs. server boundaries and keyboard shortcuts.

## About this guide

- Every chapter here focuses on practical database tasks. Technical architecture, PRDs and gap lists stay in `docs/` (including [docs/TOOLS.md](../TOOLS.md) and [docs/gaps.md](../gaps.md)).
- The same chapters also build the offline PDF and EPUB 3 Owner's Manual in `docs/booklet/`.
