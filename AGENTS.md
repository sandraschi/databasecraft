# DatabaseCraft - AGENTS.md

**Parent Hub:** [`mcp-central-docs/standards/RUST_ARTCRAFT_STANDARD.md`](../mcp-central-docs/standards/RUST_ARTCRAFT_STANDARD.md)
**Containment:** [`mcp-central-docs/standards/rust-artcraft/CONTAINMENT_AND_CRATES.md`](../mcp-central-docs/standards/rust-artcraft/CONTAINMENT_AND_CRATES.md)
**Command Bus:** [`mcp-central-docs/standards/rust-artcraft/CRAFT_COMMAND_BUS.md`](../mcp-central-docs/standards/rust-artcraft/CRAFT_COMMAND_BUS.md)

## Role in the Storytold ArtCraft Suite

DatabaseCraft is the pure-Rust relational database, schema engine, and data merge keystone for the ArtCraft creative suite:
- **Registered Control Port:** `14113`
- **File Container:** `.dbcraft` (SQLite-backed relational bundle with embedded schema metadata, query definitions, and form layouts)
- **Identity:** Relational data, schemas, and dynamic forms for creative pipelines
- **Color:** Deep Emerald / Obsidian Cyan (`#108B7E`)

## 5-Layer Containment Harness

1. **Layer 1 (Zero-Panic Policy):** All crate roots declare `clippy::deny(unwrap_used, expect_used, panic, unimplemented, todo)`. All errors return `Result<T, DatabaseCraftError>`.
2. **Layer 2 (Three-Tier Workspace Seam):**
   - `crates/databasecraft-store`: L1 storage engine wrapping `rusqlite` (WAL mode, foreign keys ON).
   - `crates/databasecraft-core`: L1 models, cross-craft exports, demo seeds, and universal `Command::dispatch`.
   - `crates/databasecraft-mcp`: L2 CLI-first binary (`databasecraft-cli`) + MCP `stdio` server (`MCP 2026-07-28`).
   - `crates/databasecraft-app`: L3 desktop app calling `databasecraft-core::dispatch` in-process with zero WebView2.
3. **Layer 3 (The Universal Command Bus):** CLI subcommands, MCP `tools/call`, and UI actions all route through `Command::dispatch`.
4. **Layer 4 (Deterministic Demo Datasets):** `ecommerce`, `film`, `kpi`, and `northwind` (commercial retail orders) deterministic datasets provide immediate verifiable schemas.
5. **Layer 5 (Definition of Done):** `just check`, `just test`, `just fmt-check` must be green.

## Stdio Invariant for MCP

In `databasecraft-cli mcp` mode:
- `stdout` is **100% pure line-delimited JSON-RPC**.
- Every log line or diagnostic MUST go to `stderr` (`eprintln!`).

## Multi-agent working rules (several agents and IDEs)

Several agents (Claude Code, OpenCode, Cursor, Windsurf and others) work on this repo from
different IDEs, sometimes at the same time. These rules exist because that went wrong once:
one agent ran a commit-all and swept another agent's half-finished manifest edits into a
release and a pushed tag, leaving the pushed tree unbuildable.

Fleet standard with the full reasoning: `mcp-central-docs/standards/MULTI_AGENT_CONCURRENCY.md`.

### Before you start

1. Run `git status` and `git log -5 --format="%h %ad %s" --date=iso`. If the tree is dirty and
   you did not make those changes, someone else is working here. Leave their files alone:
   do not reset, clean, stash or revert them.
2. One trunk: work on the default branch. Do not leave `agent/*`, feature or WIP branches
   behind. If a risky change needs isolation, use a short-lived branch or worktree, rebase it
   onto the trunk, merge it and delete it before you finish. Before pushing, `git fetch` and
   rebase onto the remote trunk.

### Committing

- Never `git add -A`, `git add .`, `git commit -a` or `git commit -am`. Name your paths:
  `git add <path> ...` then `git commit -m "..." -- <path> ...`.
- Before committing run `git diff --cached --stat` and check every file is yours.
- A manifest (`Cargo.toml`, `package.json`, `pyproject.toml`) and the files it points at go in the
  same commit. Never commit a manifest that names something not in the commit.
- Do not tag or release from a dirty tree. Before tagging, a clean clone of the exact commit must
  build and pass tests.
- Do not move or delete a published tag; add a new one. Do not force-push a shared branch.
- Do not push another agent's commits you did not read.
- The nightly job only writes snapshots to `refs/wip/*`; it never commits to a branch. Your
  uncommitted work is backed up, but that is not a substitute for committing it.

### Line endings: LF only

CRLF/LF mismatches make hooks fail and burn tokens in fix-retry loops. Rules:

- Source, config, docs and scripts are LF, UTF-8 without BOM. `.bat` and `.cmd` may be CRLF.
  Shell scripts, `.githooks/*`, Dockerfiles and anything with a `#!` line must be LF always.
- Editing an existing file: keep the line endings it already has. Use a targeted replace; never
  read the whole file and rewrite it with different endings.
- PowerShell 5.1: do not write source files with `Set-Content`, `Out-File` or `>` (they add CRLF,
  a BOM or UTF-16). Use `[System.IO.File]::WriteAllText($path, $text, (New-Object System.Text.UTF8Encoding $false))`
  and join lines with `"`n"`. Prefer the Edit/Write tools, which do not touch endings.
- The `fileops` `write_file` tool on Goliath writes LF (filesystem-mcp normalizes on write). Other
  tools may still write CRLF: check with `git ls-files --eol <files>` or run
  `D:\Dev\repos\mcp-central-docs\scripts\Set-LfEndings.ps1 -Path <files>` (or `-Changed`) before
  committing. Hook scripts and `#!` files with CRLF fail outright.
- `warning: LF will be replaced by CRLF` is noise, not an error. Do not convert files to silence it.
- If a hook (end-of-file-fixer, mixed-line-ending, formatters) rewrites files and fails, run
  `git add <your paths>` and commit once more. If it fails a second time, stop and report the hook
  output. Do not loop.
- If the repo has no `.gitattributes` with `* text=auto eol=lf`, tell the user. Do not run
  `git add --renormalize` on your own: it touches every file.
- Machine setting (owner): `git config --global core.autocrlf input` (commit LF, never convert on checkout)
  and `git config --global core.safecrlf false`.

### Hooks

`.githooks/pre-commit` rejects a commit whose Cargo manifests name workspace members or path
dependencies that are not tracked. Enable it once per clone:

    git config core.hooksPath .githooks

Do not bypass it with `--no-verify`. If it blocks you, the commit really is broken.

### Leave a trail

- Commit messages say what and why. Agent commits end with the tool's own trailer.
- Long-running work: note it in the repo's worklog or plan file so the next agent sees it.
- Name yourself as the author so history shows who did what. All agents share one git identity, so
  without this every commit reads "Sandra Schipal". Set it per session or per command, never in the
  repo config (that would rename everyone): `git -c user.name="Sandra Schipal (<tool>)" commit ...`,
  or `$env:GIT_AUTHOR_NAME` and `$env:GIT_COMMITTER_NAME` for the session. Keep the same email. The
  author name names the tool; the `Co-Authored-By` trailer names the model.
- At the end of a session, say what you left uncommitted and whose it appears to be.


## Documentation preservation and hooks

On 2026-11-20 a README "standardization" sweep across the fleet deleted project descriptions,
status sections and user warnings in nine repos. Full rules:
`mcp-central-docs/standards/CONTENT_PRESERVATION_STANDARD.md`.

- Applying any standard or template restructures; it never deletes. Move content (within the file
  or to `docs/` with a link), do not drop it. Never remove what the project is, what it is based on,
  its status (what works, what does not, what is not built) or warnings to users.
- Remove content only when Sandra explicitly asks for that removal, in this repo.
- Never add claims you have not verified (release downloads, versions, test counts, features).
- Only standards with `status: active` may be applied across repos. A change across several repos is
  done on one repo first and approved by Sandra; its commits name the tool and carry a `Sweep-Id:` line.
- `.githooks/commit-msg` blocks a commit that deletes a Markdown file, removes 20% of its lines
  (15 or more) or removes 3 or more headings. A removal Sandra asked for passes with
  `Docs-Removal-Approved: <who and why>` in the message. Enable once per clone:
  `git config core.hooksPath .githooks`. Never use `--no-verify`; if a hook blocks you, stop and ask.
