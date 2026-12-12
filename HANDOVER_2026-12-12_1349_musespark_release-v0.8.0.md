---
created: 2026-12-12T13:49:00+01:00
agent: musespark
model: muse-spark
status: done
tags: [databasecraft, release, v0.8.0]
pinned_head: 46542b4
pinned_dirty: 0
---

# Handover: DatabaseCraft v0.8.0 released

## What's happening right now

Nothing in flight. v0.8.0 is tagged, pushed, and published at
`https://github.com/sandraschi/databasecraft/releases/tag/v0.8.0` with six
assets. Tree is clean on `main` at `46542b4`. The repo claim
(`mcp-central-docs/operations/session-log/craft-claim-musespark-20261212-databasecraft.md`)
is released with this handover; databasecraft is free for the next agent.

## Last concrete action

- `914375c` docs(gates): `docs/gaps.md` (dated 2026-12-12), README feature
  matrix (Implemented/Partial/Planned, nothing removed), `.github/workflows/ci.yml`
  (Windows: fmt, clippy, test, app `--smoke`). Pushed.
- `46542b4` release: workspace 0.7.0 to 0.8.0 (4 crates, `APP_VERSION`,
  PRD, TOOLS), CHANGELOG `[Unreleased]` to `[0.8.0] - 2026-12-12`, new
  `CHANGELOG_LATEST.md`, Cargo.lock refreshed. Pushed.
- `just release-dry`: fmt, clippy, `cargo test --workspace` green (61 passed,
  0 failed, 4 ignored: 1 GUI live, 1 Ollama live, 2 Postgres/Doltgres live),
  release build + CLI/MCP smoke green, dist staged.
- `just release`: full gates re-run green, tag `v0.8.0` pushed, GitHub release
  created from CHANGELOG_LATEST.md, 6 assets uploaded (plain exes
  `databasecraft.exe` 21.7 MB + `databasecraft-cli.exe` 6.5 MB, setup
  installer 7.9 MB, portable zip extra, `.mcpb` 2.6 MB, SHA256SUMS.txt).

## Context the next agent needs

- **Untagged history.** CHANGELOG entries v0.6.0/v0.7.0 existed with no tags or
  GitHub releases (latest was v0.5.0 from 2026-11-01). v0.8.0 ships all of it;
  recorded in `docs/gaps.md` history notes so nobody re-investigates.
- **Known warnings, not regressions.** `cargo` reports unused `uuid` (core)
  and `chrono` (store) deps; recorded in `docs/gaps.md`.
- **PRD test count is stale.** `docs/PRD.md` line 8 still says "34 tests";
  measured 61 passed on 2026-12-12. Left untouched (docs-only staleness, needs
  owner wording, not a silent number swap).
- **Next work** is Tier 5.3 Dolt History workspace per the 2026-12-09 handover;
  this session did release only, no feature code.
- **Left uncommitted:** nothing. No `.bak` files remain (removed after use).
  `dist/` is gitignored build output, restaged by the release and not committed.

## Deliberately not done

- README manual links still point at the v0.5.0 booklet (EPUB/PDF). The
  booklet was not rebuilt for v0.8.0; changing the links without new files
  would add an unverified claim.
- No Access import, DuckDB, TLS, or History workspace: all Planned, see matrix.
