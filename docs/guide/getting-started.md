# Getting started

This chapter takes you from installing DatabaseCraft to opening a database, exploring the Relational Canvas and running your first query.

## Install DatabaseCraft

- **Scripted install on Windows (recommended)**:
  ```powershell
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts\install-craft.ps1
  ```
  Installs `databasecraft-app.exe` and `databasecraft-cli.exe`. Add `-RegisterClients` to wire MCP into installed IDEs, or `-Mcpb` for Claude Desktop.
- **Launch**: start from the Start menu or run `cargo run -p databasecraft-app -- --control 14113`.

## Open your own database or seed a demo

![DatabaseCraft Dashboard in German locale](../screenshots/03_databasecraft_dashboard_de.png)

1. **Open an existing file**: choose **File -> Open** to open any `.sqlite`, `.db` or `.dbcraft` file (DatabaseCraft leaves its existing journal mode untouched), or pick from **Open Recent** and **File -> Saved Connections**.
2. **Or seed a realistic demo**: open **Domain Constructor (`F9`)** (or run `databasecraft-cli seed-demo --name ecommerce` / `northwind` / `film` / `executive`) to build a multi-table database with real foreign keys.
3. **Switch navigation, skins and languages**:
   - **View -> Sidebar / Button bar / None** switches navigation chrome.
   - **View -> Interface Theme** selects across 11 skins.
   - **View -> Language** switches across 7 locales (`en`, `de`, `fr`, `es`, `ja`, `ko`, `zh`; non-English translations are machine-generated and unreviewed).
   - Press `Ctrl+K` for the Command Palette or `Ctrl+J` for the read-only local Ollama Chat Dock.
