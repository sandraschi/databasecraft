# PostgreSQL, Doltgres version history and Access import

## Connecting to PostgreSQL and Doltgres

Choose **File -> Connect to PostgreSQL / Doltgres** (or pass `--db postgres://user:pass@host:port/db` on the CLI):
- Enter host, port, database, user and masked password (passwords are never stored on disk).
- **TLS encryption**: configure **Encryption (TLS)** (`disable`, `prefer`, `require`, `verify-ca`, `verify-full`) and optional `sslrootcert` CA file (`prefer` is the default).
- **Saved Connections (`File -> Saved Connections`)**: bookmark local files and server endpoints by name and run **Check all** for reachability and Doctor status (server bookmarks always prompt for the password on connect).
- *Note:* browse, query, edit, Relational Canvas and NLQ work on PostgreSQL/Doltgres; SQLite-only features (vectors, FTS5, profiler, doctor, salvage, CSV/JSON/Access import, saved perspectives) report "only available for SQLite".

## Doltgres version history (`History` view)

When connected to a **Doltgres** server, open **History** to:
- Browse commits, see changed tables and row diffs between any two commits or branches, and inspect **"Who changed this row?"** cell by cell.
- View tables **as of** any commit or date (`databasecraft-cli history as-of customers 2026-12-23`).
- Switch branches/commits or commit pending changes with a confirmation prompt.

## Importing Microsoft Access (`.mdb` / `.accdb`)

Choose **File -> Import Access Database...** (or `databasecraft-cli import-access old.accdb --to new.dbcraft`; password via `DATABASECRAFT_ACCESS_PASSWORD`):
- Reads the Access file strictly read-only and creates a new SQLite file containing tables, keys, indexes, enforced relationships, attachments (`<Table>_<Column>`), and multi-value fields (as JSON lists).
- Saved queries and VBA code are preserved as readable text (never executed); forms, reports and macros are listed in the saved **Access Import Report** (`File -> Access Import Report...`).
