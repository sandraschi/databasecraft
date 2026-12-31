# Working headless, CLI, MCP and shortcuts

## Command-line tool (`databasecraft-cli`)

```powershell
# Status, watchdog, demo seeding and schema inspection
databasecraft-cli status
databasecraft-cli watchdog
databasecraft-cli seed-demo --name ecommerce
databasecraft-cli schema-relations --table categories
databasecraft-cli query --sql "SELECT id, name FROM categories;"

# Full-text search, schema diff, Access import and cross-craft merge
databasecraft-cli text-search "muller wien" --db shop.dbcraft
databasecraft-cli text-index --table customers --db shop.dbcraft
databasecraft-cli diff --db1 a.dbcraft --db2 b.dbcraft
databasecraft-cli import-access old.accdb --to new.dbcraft
databasecraft-cli export-merge --query "SELECT sku, title, price FROM products;" --target designcraft

# Atomic batch insert and multi-statement transactions (up to 10,000 per call)
databasecraft-cli batch-insert --table people --records @people.json
databasecraft-cli transaction --statements '[{"sql":"UPDATE accounts SET balance = balance - ?1 WHERE id = ?2","params":[30,1]}]'
```

## MCP stdio server (`databasecraft-cli mcp`)

Speaks JSON-RPC 2.0 (`MCP 2026-07-28`) over `stdio` on registered control port `14113` with bundled `skill://` resources (`db_skill_read`). Full tool schemas: [docs/TOOLS.md](../TOOLS.md).

## Troubleshooting and safety notes

- **Headless CI smoke check**: run `cargo run -p databasecraft-app -- --smoke` (needs no GPU).
- **SQLite-only tools on PostgreSQL**: vectors, FTS5, profiler, doctor, salvage, Access import and saved perspectives apply to SQLite files only.
- **Passwords**: server and Access passwords are never saved to disk.

## Keyboard shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl + K` | Command Palette |
| `Ctrl + J` | Toggle read-only local Ollama Chat Dock |
| `F1` | Keyboard Shortcuts |
| `F2` / `F3` / `F4` | Relational Canvas / Table Data / SQL Console |
| `F5` | Reload |
| `F6` / `F7` / `F8` | RAG / Profiler / Doctor |
| `F9` / `F10` / `F11` / `F12` | Domain Constructor / Cross-Craft Export / Alerts / Schema |
| Double-click column divider | Reset column width |
