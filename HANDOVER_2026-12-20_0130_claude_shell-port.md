# Handover 2026-12-20 - claude - DatabaseCraft shell port + i18n

Sandra's ask (2026-12-19): DatabaseCraft did not match craft standards: ugly, no
skinning, no help, no switchable sidebar/button bar, no i18n, no standard menu
bar. Chosen: port onto craft-biz-ui `Shell<SuiteApp>` (like DevCraft) and fill
all 7 locales now.

## Done (commits 47784ba..b43196a on main, not pushed)

- core: MCP tool catalog moved to `databasecraft-core::tools`; `i18n` module on
  craft-i18n (rev 249a41bd, same as craft-biz-ui) with 9 catalogs (en source,
  de/fr/es/ja/ko/zh machine unreviewed, en-XA/ar-XB pseudo via
  `scripts/pseudo_locales.py`).
- app: views split into `gui/view_*.rs`; hand-rolled menu bar, rail, top bar
  and dialogs removed; `suite.rs` implements `SuiteApp` (13 views, F-keys,
  nav groups with badges, Insert/Modify/Commands menus, Window list, Language
  menu with Auto, docs embedded in Help); `control.rs` holds the control
  channel; Preferences became the Settings view.
- Gates (2026-12-20): `cargo fmt`, `cargo clippy --workspace --all-targets -D
  warnings` clean, `cargo test --workspace` 91 passed / 0 failed / 4 ignored,
  `databasecraft --smoke` menu parity + tofu OK in de and en.

## Seen on screen

Launched with `--demo`: shell menus, grouped sidebar with badge, Demo data /
Alerts / Commands / Signals top actions, dashboard; F3 opened Table Data with
the Data Sources panel. Mouse clicks injected by computer-use did not register
(no hover, menus did not open); keyboard did. The old build showed the same
symptom before the port. Not yet compared against DevCraft under the same tool,
so unknown whether it is the app or the injector. Check by hand.

## Not done

- View bodies and chat dock still English literals (docs/gaps.md).
- Shell chrome (File/Edit/View/Window/Help) is de/en only from craft-biz-ui.
- Visual check of skins, button-bar mode, Help windows, German/Japanese.
- Translations need a human review (docs/i18n.md).
- Independent verification of this block by another agent (fleet rule).
