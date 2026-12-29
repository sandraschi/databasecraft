# Build Log - DatabaseCraft

## v0.9.0 - 2026-12-29

- **Built and published by**: claude (Claude Opus 5.6, Claude Code session on Goliath), from `6a6f0fc`, with
  `release.ps1 -SkipGates -Publish`. fmt, clippy and 188 tests were run before on the same code; the commits after
  that run changed only documents.
- **NSIS gate**: `TAURI_PRODUCTION_PITFALLS.md`, only the Phase 1 list and sections A and B were read. This is a
  plain Rust app: the Tauri, web frontend and Python sidecar items do not apply.
- **Failures found while preparing**:
  - The programs needed `VCRUNTIME140.dll` (BUG-141), and a console window opened beside the app. Fixed with
    `+crt-static` in `.cargo/config.toml` and `windows_subsystem`; a test fails when the runtime setting is lost.
  - The setup had no check for running copies. Installer script taken from devcraft, release script from the
    shared template.
  - The commit guard refused to replace the 0.8.0 text in `CHANGELOG_LATEST.md`. It stays below the new notes.
- **Release files**: `databasecraft.exe` (28.9 MB), `databasecraft-cli.exe` (8.7 MB),
  `databasecraft-0.9.0-setup.exe` (10.8 MB), `databasecraft-0.9.0-windows-x64-portable.zip`,
  `databasecraft-v0.9.0.mcpb` (3.6 MB), `SHA256SUMS.txt`. Downloaded again, all checksums match.
- **Installer run**: Windows Sandbox without `VCRUNTIME140.dll`, before publishing and again with the published
  setup: installs, CLI and MCP answer, the app starts from the Start menu and stays open, no console window,
  a second setup stops with exit code 2 while the app runs, uninstalls without leaving its folder or shortcut.
- **CI**: `6a6f0fc` passed on Windows before publishing.
- **Not done**: files are not signed. The bundle was not installed in Claude Desktop. The manual is still the
  one for v0.5.0. `databasecraft.exe` carries no version information in its file properties.
