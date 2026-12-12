---
created: 2026-12-12T21:52:00+01:00
agent: musespark
model: muse-spark
status: done
tags: [databasecraft, ui, dashboard, chat, skins, help, skills]
pinned_head: 34e06d0
pinned_dirty: 0
---

# Handover: app overhaul, dashboard, chat, skins, help, skill

## What's happening right now

Nothing in flight. Six commits on `main` (up to `34e06d0`), tree clean,
full gates green (fmt, clippy `-D warnings`, 82 passed / 0 failed /
4 ignored live-only, app `--smoke` OK). The UI claim is released with this
handover; databasecraft is free. NOT released: the last published release
is still v0.8.0, which predates this work.

## Last concrete action

Oldest first, all pushed to `main`:

- `b96ba85` core: `skills/databasecraft-workflow/SKILL.md` (one source),
  `core::skills` bundle with folder/frontmatter/size/ASCII tests,
  `llm::chat_text` (plain text, `num_ctx` 16384, errors are errors),
  `LlmConfig.engine` field, file persistence with env overrides, roundtrip
  tests. New `clippy.toml` allows expect/unwrap in tests (craft-biz
  precedent; the zero-panic harness for non-test code is unchanged).
- `9cd575d` mcp: `resources/list` + `resources/read` (`skill://` URIs,
  unknown URIs return -32002), `db_skill_read` tool, CLI `skills`
  list/show/export, manifest gains `db_skill_read` and the missing
  `db_export_datasette`. Verified live over stdio. Skill tool-ref test
  caught two wrong names (`db_canvas_query`, `db_canvas_compile_sql`;
  real names are `canvas_query`, `canvas_compile`) before commit.
- `091fee7` app: Dashboard home tab (KPI cards, quick actions, recent
  databases, watchdog glance, model status; default tab now Dashboard),
  craft-biz-ui skins adopted (SkinState persisted per user, picker in
  Preferences, skin-driven visuals every frame), engine label cached and
  refreshed on every store switch. Test default-tab expectation updated.
- `fe4936f` app: right-hand chat dock (Window > Chat, Ctrl+J, bounded
  sizes, wrap mode, right-to-left Send), local Ollama Q&A over the skill
  plus live status, model pill, View prompt with part sizes, Clear,
  cancel, JSONL transcripts with off switch. Preferences gains a Local
  model section (URL, discovered picker + Refresh, engine radio, save,
  no-model guard pointing at Settings).
- `d1594d5` app: 10-item Help menu, tabbed Help Center (kit) with
  Get Started, Functions, Usage, Tips, Pitfalls, Planned, Skills, Other
  Crafts, Docs tabs plus the embedded skill; HELP.md gains Planned
  Extensions + Other Crafts and correct `databasecraft-cli` binary names.
  Old flat ProjectDocs dialog removed; palette and shortcuts updated
  (Dashboard palette item, Ctrl+J row).
- `34e06d0` docs: matrix and gaps cover the new surfaces; README test
  count updated to the measured 82.

## Decisions Sandra made in chat (recorded)

- Release v0.8.0 with gate fixes first, then publish (earlier today, done).
- Parked: user-manual booklet screenshots (repeated image). Still open,
  and now more stale since the UI changed.
- Hook exception: `.githooks/pre-commit` now skips path deps escaping the
  repo root, because the shared-crate rule requires the cross-repo
  `craft-biz-ui` dep and the hook could only verify in-repo paths.
  Out-of-tree deps are owned upstream; this adoption records
  craft-biz @ f9a65f4.

## Deviations and open items (deliberately not done)

- Chat is v1 pure Q&A (the standard's "Tools off" mode). No tool calling,
  no confirm cards; writes stay in the NLQ console. Recorded in gaps.md.
- Chat transcripts have Clear + off switch but no viewer; JSONL lives at
  `%LOCALAPPDATA%/databasecraft/chat/`.
- No kittest render tests for the new surfaces; verification is unit tests
  plus `--smoke`. Suggested follow-up, not a gate failure.
- `gui.rs` is still one large file (Tier 5.0 split queued, unchanged).
- HELP.md line 8 seed list and line 7 launch command were already correct
  (verified against `DemoKind` and package names); only binary names fixed.
- PRD still says "34 tests" and the manual links still point at the v0.5.0
  booklet (both pre-existing, noted in the v0.8.0 handover).

## Test report (measured 2026-12-12)

`cargo test --workspace`: 82 passed, 0 failed, 4 ignored (1 GUI live,
1 Ollama live, 2 Postgres/Doltgres live). `cargo fmt --all --check`,
`cargo clippy --workspace --all-targets --all-features -- -D warnings`,
and `cargo run -p databasecraft-app -- --smoke` all green.
