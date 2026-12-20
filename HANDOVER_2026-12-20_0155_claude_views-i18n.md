# Handover 2026-12-20 01:55 - claude - views i18n, file split, craft-biz 7 locales

Follows `HANDOVER_2026-12-20_0130_claude_shell-port.md`.

## Done

- Every DatabaseCraft view body, dialog, status message and the chat dock is
  wrapped in `tl!`/`tlf!`/`tln!` (LLM prompts and database values stay English).
  400 strings and 6 plurals added to all catalogs (non-English machine,
  unreviewed), en-XA and ar-XB regenerated. `core::i18n::fmt` now uses
  `fmt_plain` (egui would draw bidi isolate marks).
- `gui.rs` 2.4k -> 400 lines (+ files, actions, cells, canvas_edit,
  canvas_state, panels); `gui/view_canvas.rs` 1.8k -> 150 (+ canvas_bar,
  canvas_grid).
- Mouse "bug": not an app bug. `test_mouse_clicks_reach_menus_and_sidebar`
  feeds real pointer events and passes; the computer-use injection missed.
- craft-biz (other repo, local main, NOT pushed): 196573a (another session's
  uncommitted nav collapse WIP, committed as found), a3343e3 (seven-locale
  catalog + fr/es/ja/ko/zh tsv), fb26420 (shell chrome in all locales, 0.3.8),
  33fff49 (README). craft-biz workspace: 166 tests pass.
- DatabaseCraft commits 5b6054e..27fb177, NOT pushed. fmt, clippy -D warnings,
  92 tests, --smoke clean against the pinned craft-biz v0.3.6.

## Next step

1. Sandra approves: push craft-biz main and tag v0.3.8.
2. DatabaseCraft: `crates/databasecraft-app/Cargo.toml` craft-biz + craft-biz-ui
   tag v0.3.6 -> v0.3.8, `cargo update -p craft-biz-ui -p craft-biz`, and in
   `main.rs` `Window::ui` replace `set_lang_de(lang == Lang::De)` with
   `set_lang(lang.code())`. Then the shell menus follow all 7 locales.
3. Push DatabaseCraft (5b6054e..27fb177 and step 2).

## Open

- `gui/canvas_grid.rs` (1.2k lines) is one method of nested closures; needs a
  real refactor. `gui/view_ops.rs` ~800 lines.
- No test yet that fails when a `tl!` key is missing from en.tsv (checked by a
  scratch extractor this session: 0 missing).
- Independent verification (Craft rule: never verify your own work).
- `.bak` files under `crates/databasecraft-app/src` (gitignored) can be deleted.
