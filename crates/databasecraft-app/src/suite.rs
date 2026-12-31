//! DatabaseCraft as a craft-biz-ui `SuiteApp`: the shared shell draws the
//! menu bar (File, Edit, View, Insert, Modify, Commands, Window, Help), the
//! sidebar or button bar (View > Sidebar / Button bar / None), the status
//! bar, skins (View > Interface Theme), the language menu, the command
//! palette, the shortcut sheet and the Help Center. This file says what
//! DatabaseCraft puts into each of them.

use crate::gui::{ActiveTab, AiSubTab, CanvasDensity, DatabaseCraftGui, HELP_TEXT, IN_MEMORY};
use crate::said;
use craft_biz::bus::Bus;
use craft_biz_ui::app::{AppMenus, Frame, NavEntry, SuiteApp, Wiring};
use craft_biz_ui::help::{AppInfo, Doc};
use craft_biz_ui::menu::{Item, Menu};
use craft_biz_ui::Tone;
use databasecraft_core::canvas::CanvasCompiler;
use databasecraft_core::i18n::Lang;
use databasecraft_core::models::ExportTarget;
use databasecraft_core::{dispatch, tools, Command, APP_VERSION};
use eframe::egui::{self, Key, Modifiers, Ui};
use serde_json::Value;
use std::path::PathBuf;

/// Shell view index of every tab, in rail order.
pub const TABS: [ActiveTab; 16] = [
    ActiveTab::Dashboard,
    ActiveTab::Connections,
    ActiveTab::Canvas,
    ActiveTab::Tables,
    ActiveTab::Query,
    ActiveTab::Search,
    ActiveTab::History,
    ActiveTab::Schema,
    ActiveTab::AiWorkflows,
    ActiveTab::Rag,
    ActiveTab::Profiler,
    ActiveTab::Doctor,
    ActiveTab::Constructor,
    ActiveTab::Export,
    ActiveTab::Alerts,
    ActiveTab::Settings,
];

pub fn view_of(tab: ActiveTab) -> usize {
    TABS.iter().position(|t| *t == tab).unwrap_or(0)
}

pub fn tab_of(view: usize) -> ActiveTab {
    TABS.get(view).copied().unwrap_or(ActiveTab::Dashboard)
}

/// Function key that opens a view (F1 is Help, F5 is Reload in the shell).
fn view_key(tab: ActiveTab) -> Option<Key> {
    Some(match tab {
        ActiveTab::Canvas => Key::F2,
        ActiveTab::Tables => Key::F3,
        ActiveTab::Query => Key::F4,
        ActiveTab::Rag => Key::F6,
        ActiveTab::Profiler => Key::F7,
        ActiveTab::Doctor => Key::F8,
        ActiveTab::Constructor => Key::F9,
        ActiveTab::Export => Key::F10,
        ActiveTab::Alerts => Key::F11,
        ActiveTab::Schema => Key::F12,
        _ => return None,
    })
}

fn tab_label(tab: ActiveTab) -> String {
    match tab {
        ActiveTab::Dashboard => tl!("Dashboard"),
        ActiveTab::Connections => tl!("Connections"),
        ActiveTab::Canvas => tl!("Relational Canvas"),
        ActiveTab::Tables => tl!("Table Data"),
        ActiveTab::Query => tl!("SQL & NLQ Console"),
        ActiveTab::Search => tl!("Search Tables"),
        ActiveTab::History => tl!("History"),
        ActiveTab::Schema => tl!("Schema & ERD"),
        ActiveTab::AiWorkflows => tl!("AI Workflows"),
        ActiveTab::Rag => tl!("RAG & Vectors"),
        ActiveTab::Profiler => tl!("Data Profiler"),
        ActiveTab::Doctor => tl!("Doctor & Repair"),
        ActiveTab::Constructor => tl!("Domain Constructor"),
        ActiveTab::Export => tl!("Cross-Craft Export"),
        ActiveTab::Alerts => tl!("Alerts & Watchdog"),
        ActiveTab::Settings => tl!("Settings"),
    }
}

fn tab_icon(tab: ActiveTab) -> &'static str {
    match tab {
        ActiveTab::Dashboard => "\u{25C6}",
        ActiveTab::Connections => "\u{21C4}",
        ActiveTab::Canvas => "\u{25A6}",
        ActiveTab::Tables => "\u{25A4}",
        ActiveTab::Query => "\u{2261}",
        ActiveTab::Search => "\u{2315}",
        ActiveTab::History => "\u{21BA}",
        ActiveTab::Schema => "\u{25C8}",
        ActiveTab::AiWorkflows => "\u{2726}",
        ActiveTab::Rag => "\u{25C9}",
        ActiveTab::Profiler => "\u{25D4}",
        ActiveTab::Doctor => "\u{271A}",
        ActiveTab::Constructor => "\u{25A3}",
        ActiveTab::Export => "\u{21E5}",
        ActiveTab::Alerts => "\u{25B2}",
        ActiveTab::Settings => "\u{2699}",
    }
}

/// The user guide in `lang`. Its `## ` headings stay English in every language:
/// the Help Center finds its tabs by them and shows its own translated titles.
pub(crate) fn help_text(lang: Lang) -> &'static str {
    match lang {
        Lang::En | Lang::Pseudo => HELP_TEXT,
        Lang::De => include_str!("../help/HELP.de.md"),
        Lang::Fr => include_str!("../help/HELP.fr.md"),
        Lang::Es => include_str!("../help/HELP.es.md"),
        Lang::Ja => include_str!("../help/HELP.ja.md"),
        Lang::Ko => include_str!("../help/HELP.ko.md"),
        Lang::Zh => include_str!("../help/HELP.zh.md"),
    }
}

/// Where the chosen interface language is kept ("auto" or a locale code).
fn locale_file() -> Option<PathBuf> {
    crate::recent::config_file().map(|f| f.with_file_name("locale.txt"))
}

pub fn load_locale() -> String {
    locale_file()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "auto".to_string())
}

fn save_locale(code: &str) -> Result<(), String> {
    let file = locale_file().ok_or("no per-user config directory")?;
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(file, code).map_err(|e| e.to_string())
}

impl DatabaseCraftGui {
    /// The interface locale: the saved choice, or the system language for
    /// "auto". A CJK locale on a machine without a CJK face would draw boxes,
    /// so it falls back to English there.
    pub fn loc(&self) -> Lang {
        let setting = self.locale.trim().to_ascii_lowercase();
        let lang = if setting.is_empty() || setting == "auto" {
            databasecraft_core::i18n::system_lang()
        } else {
            Lang::from_code(&setting)
        };
        if matches!(lang, Lang::Ja | Lang::Ko | Lang::Zh) && !cjk_available(lang) {
            return Lang::En;
        }
        lang
    }

    /// The open database's name for people.
    pub(crate) fn db_label(&self) -> String {
        if self.current_db_label == IN_MEMORY {
            tl!("in-memory database")
        } else {
            self.current_db_label.clone()
        }
    }

    /// Locales the language menu offers: complete catalogs whose script the
    /// fonts on this machine draw.
    pub(crate) fn offered_locales() -> Vec<Lang> {
        databasecraft_core::i18n::offered()
            .iter()
            .copied()
            .filter(|l| !matches!(l, Lang::Ja | Lang::Ko | Lang::Zh) || cjk_available(*l))
            .collect()
    }

    /// What opening a view does besides showing it (the old rail's behaviour).
    fn on_enter(&mut self, tab: ActiveTab) {
        match tab {
            ActiveTab::Canvas if self.canvas_spec.is_none() => {
                if let Some(t) = self.selected_table.clone() {
                    self.init_canvas_for_table(&t);
                }
            }
            ActiveTab::Profiler if self.profiler_result.is_none() => self.run_profiler(),
            ActiveTab::Doctor if self.diagnostic_report.is_none() => self.run_diagnostics(),
            ActiveTab::Constructor if self.constructor_blueprints_list.is_none() => {
                self.load_blueprints()
            }
            ActiveTab::Alerts => self.refresh_notifications(),
            // Others commit too: read branches and commits again.
            ActiveTab::History => self.history.loaded = false,
            _ => {}
        }
    }

    fn go(&mut self, tab: ActiveTab, f: &mut Frame) {
        self.active_tab = tab;
        self.on_enter(tab);
        f.goto(view_of(tab));
    }

    fn reset_column_widths(&mut self) {
        self.canvas_column_widths.clear();
        if let Some(ref mut spec) = self.canvas_spec {
            for col in &mut spec.columns {
                col.width_px = None;
            }
            for inlined in &mut spec.inlined_lookups {
                inlined.width_px = None;
            }
        }
        self.status_message = tl!("Column widths reset");
    }

    fn export_to(&mut self, target: ExportTarget, f: &mut Frame) {
        self.export_target = target;
        self.generate_export();
        self.go(ActiveTab::Export, f);
    }

    fn demo_list() -> [(String, &'static str); 4] {
        [
            (tl!("Northwind Traders (customers, orders)"), "northwind"),
            (tl!("Ecommerce catalog"), "ecommerce"),
            (tl!("Film production takes"), "film"),
            (tl!("Executive KPI metrics"), "kpi"),
        ]
    }

    fn demo_items() -> Vec<Item> {
        Self::demo_list()
            .into_iter()
            .map(|(label, name)| Item::action(label, &format!("seed:{name}")))
            .collect()
    }
}

fn cjk_available(lang: Lang) -> bool {
    let key = match lang {
        Lang::Ja => "ui-cjk-ja",
        Lang::Ko => "ui-cjk-ko",
        Lang::Zh => "ui-cjk-zh",
        _ => return true,
    };
    craft_biz_ui::theme::cjk_fonts_found().contains(&key)
}

impl SuiteApp for DatabaseCraftGui {
    fn name(&self) -> &'static str {
        "DatabaseCraft"
    }

    fn id(&self) -> &'static str {
        "databasecraft"
    }

    fn tone(&self) -> Tone {
        Tone::Teal
    }

    fn version(&self) -> &'static str {
        APP_VERSION
    }

    fn tools(&self) -> Vec<Value> {
        tools::tools_list().as_array().cloned().unwrap_or_default()
    }

    fn call(&mut self, tool: &str, args: &Value) -> Result<Value, String> {
        let out = tools::call_tool(&self.runtime, &self.store, tool, args);
        if out.get("success").and_then(Value::as_bool) == Some(false) {
            return Err(out
                .get("error")
                .and_then(Value::as_str)
                .map_or_else(|| tl!("the tool failed"), said));
        }
        Ok(out)
    }

    fn reload(&mut self) -> Result<(), String> {
        self.refresh_tables();
        self.refresh_notifications();
        Ok(())
    }

    fn nav(&self, _f: &Frame) -> Vec<NavEntry> {
        TABS.iter()
            .enumerate()
            .map(|(i, tab)| {
                let mut e = NavEntry::new(tab_icon(*tab), tab_label(*tab)).view(i);
                e = match tab {
                    ActiveTab::Dashboard => e.group(tl!("Workspace")),
                    ActiveTab::AiWorkflows => e.group(tl!("AI")),
                    ActiveTab::Profiler => e.group(tl!("Operations")),
                    ActiveTab::Settings => e.group(tl!("App")),
                    _ => e,
                };
                match tab {
                    ActiveTab::Tables if !self.tables.is_empty() => {
                        e.badge(self.tables.len(), Tone::Teal)
                    }
                    ActiveTab::Alerts if self.unread_alerts_count > 0 => {
                        e.badge(self.unread_alerts_count, Tone::Danger)
                    }
                    _ => e,
                }
            })
            .collect()
    }

    fn view(&mut self, ui: &mut Ui, view: usize, f: &mut Frame) {
        let shown = tab_of(view);
        if self.last_shell_view != Some(view) {
            // The shell switched views (rail, button bar, menu, palette).
            self.last_shell_view = Some(view);
            self.active_tab = shown;
            self.on_enter(shown);
        } else if self.active_tab != shown {
            // The app switched (chat dock, a dialog) since the last frame.
            f.goto(view_of(self.active_tab));
        }

        self.follow_shell_dark(f.dark);
        self.paint_skin(ui.ctx());
        self.paint_page_backdrop(ui);
        let ctx = ui.ctx().clone();
        self.poll_nlq(&ctx);
        self.show_pg_connect_dialog(&ctx);
        self.access_windows(&ctx);
        if self.import_dialog_open {
            self.import_dialog(&ctx);
        }

        match self.active_tab {
            ActiveTab::Canvas | ActiveTab::Tables => {
                egui::Panel::left("data_sources")
                    .resizable(true)
                    .default_size(220.0)
                    .min_size(180.0)
                    .show(ui, |ui| self.data_sources(ui));
                if self.active_tab == ActiveTab::Canvas {
                    self.perspective_strip(ui);
                    ui.separator();
                    self.on_page(ui, Self::view_canvas);
                } else {
                    self.on_page(ui, Self::view_tables);
                }
            }
            ActiveTab::Dashboard => self.view_dashboard(ui),
            ActiveTab::Connections => self.on_page(ui, Self::view_connections),
            ActiveTab::Search => self.on_page(ui, Self::view_search),
            ActiveTab::History => self.on_page(ui, Self::view_history),
            ActiveTab::Query => self.on_page(ui, Self::view_query),
            ActiveTab::Schema => self.on_page(ui, Self::view_schema),
            ActiveTab::AiWorkflows => self.on_page(ui, Self::view_ai),
            ActiveTab::Rag => self.on_page(ui, Self::view_rag),
            ActiveTab::Profiler => self.on_page(ui, Self::view_profiler),
            ActiveTab::Doctor => {
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| self.view_doctor(ui));
            }
            ActiveTab::Constructor => {
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| self.view_constructor(ui));
            }
            ActiveTab::Export => self.on_page(ui, Self::view_export),
            ActiveTab::Alerts => self.view_alerts(ui),
            ActiveTab::Settings => self.view_settings(ui),
        }

        if self.active_tab != shown {
            f.goto(view_of(self.active_tab));
        }
    }

    fn chat_panel(&mut self, ui: &mut Ui) {
        self.chat_dock(ui);
    }

    fn top_actions(&mut self, ui: &mut Ui, f: &mut Frame) {
        self.skin_buttons(ui);
        ui.separator();
        let alerts = if self.unread_alerts_count > 0 {
            tlf!("Alerts ({n})", "n" => self.unread_alerts_count)
        } else {
            tl!("Alerts")
        };
        if ui.button(alerts).clicked() {
            self.go(ActiveTab::Alerts, f);
        }
        ui.menu_button(tl!("Demo data"), |ui| {
            for (label, name) in Self::demo_list() {
                if ui.button(label).clicked() {
                    self.seed_preset(name);
                    ui.close();
                }
            }
        });
    }

    fn bus(&self) -> &Bus {
        &self.bus
    }

    fn wiring(&self) -> Wiring {
        // Cross-craft data goes out as files and over the control port, not
        // as bus events: nothing consumed or emitted on the bus yet.
        (Vec::new(), Vec::new())
    }

    fn status_info(&self) -> String {
        let mut parts = vec![
            self.db_label(),
            self.engine_label.clone(),
            tln!("{n} table", "{n} tables", self.tables.len()),
        ];
        if let Some(ms) = self.query_latency_ms {
            parts.push(tlf!("last query {ms} ms", "ms" => ms));
        }
        if !self.status_message.is_empty() {
            parts.push(self.status_message.clone());
        }
        parts.join("  |  ")
    }

    fn select(&mut self, key: &str) {
        if self.tables.iter().any(|t| t == key) {
            self.selected_table = Some(key.to_string());
            self.load_table_data(key);
            self.init_canvas_for_table(key);
            self.active_tab = ActiveTab::Canvas;
        }
    }

    fn smoke_tool(&self) -> &'static str {
        "db_status"
    }

    fn menus(&self, _f: &Frame) -> AppMenus {
        let cmd = Modifiers::COMMAND;
        let cmd_shift = Modifiers::COMMAND | Modifiers::SHIFT;
        let current = self.loc();
        let auto = self.locale.trim().eq_ignore_ascii_case("auto");
        let mut language: Vec<Item> = Self::offered_locales()
            .into_iter()
            .map(|l| Item::action(l.display_name(), l.code()).checked(!auto && l == current))
            .collect();
        language.push(Item::sep());
        language.push(Item::action(tl!("Auto (system)"), "auto").checked(auto));

        let density = |d: CanvasDensity, label: String, id: &str| {
            Item::action(label, id).checked(self.canvas_density == d)
        };
        let mut window: Vec<Item> = TABS
            .iter()
            .map(|tab| {
                let item = Item::view(tab_label(*tab), view_of(*tab));
                match view_key(*tab) {
                    Some(k) => item.key(Modifiers::NONE, k),
                    None => item,
                }
            })
            .collect();
        window.push(Item::sep());
        window.push(
            Item::action(tl!("Chat"), "chat.toggle")
                .key(cmd, Key::J)
                .checked(self.chat.open),
        );

        AppMenus {
            file_new: vec![
                Item::action(tl!("New In-Memory Database"), "db.new_memory").key(cmd, Key::N),
                Item::action(tl!("New Database File..."), "db.new_file").key(cmd_shift, Key::N),
                Item::action(tl!("Connect to PostgreSQL / Doltgres..."), "db.connect_pg"),
                Item::action(tl!("Saved Connections..."), "db.connections"),
                Item::sep(),
                Item::action(tl!("Import CSV / JSON..."), "db.import"),
                Item::action(tl!("Import Access Database..."), "db.import_access"),
                Item::action(tl!("Access Import Report..."), "db.access_report"),
                Item::sub(tl!("Demo Datasets"), Self::demo_items()),
            ],
            save_as: Some(Item::action(tl!("Save Copy As..."), "db.save_copy")),
            export: vec![
                Item::action(tl!("Export Query Result as CSV..."), "db.export_csv"),
                Item::action(tl!("Export for DeckCraft (slides)"), "export:deck").key(cmd, Key::E),
                Item::action(tl!("Export for DesignCraft (tokens)"), "export:design"),
                Item::action(tl!("Export for WordCraft (report)"), "export:word"),
                Item::action(tl!("Export for GridCraft (sheet)"), "export:grid"),
            ],
            view: Vec::new(),
            middle: vec![
                Menu::new(
                    tl!("Insert"),
                    vec![
                        Item::action(tl!("Related Table (1:N)..."), "canvas.fields"),
                        Item::action(tl!("Lookup Column (N:1)..."), "canvas.fields"),
                        Item::action(tl!("Foreign Key Label..."), "canvas.fields"),
                        Item::action(tl!("Rollup (SUM / COUNT / AVG)..."), "canvas.fields"),
                        Item::sep(),
                        Item::action(tl!("Document into RAG Store..."), "rag.insert"),
                        Item::action(tl!("Synthetic Rows..."), "ai.synthetic"),
                    ],
                )
                .id("insert"),
                Menu::new(
                    tl!("Modify"),
                    vec![
                        Item::action(tl!("Fields & Joins..."), "canvas.fields"),
                        Item::sub(
                            tl!("Row Density"),
                            vec![
                                density(CanvasDensity::Compact, tl!("Compact"), "density:compact"),
                                density(
                                    CanvasDensity::Standard,
                                    tl!("Standard"),
                                    "density:standard",
                                ),
                                density(CanvasDensity::Relaxed, tl!("Relaxed"), "density:relaxed"),
                            ],
                        ),
                        Item::action(tl!("Live SQL Drawer"), "canvas.sql_drawer")
                            .checked(self.canvas_show_sql_drawer),
                        Item::action(tl!("Reset Column Widths"), "canvas.reset_widths"),
                        Item::sep(),
                        Item::action(tl!("Vacuum & Optimize Database"), "db.vacuum"),
                        Item::action(tl!("Diagnose & Repair Database"), "db.repair"),
                    ],
                )
                .id("modify"),
                Menu::new(
                    tl!("Commands"),
                    vec![
                        Item::action(tl!("Compile Canvas to SQL"), "canvas.compile"),
                        Item::action(tl!("Save Perspective As..."), "canvas.save_as"),
                        Item::sep(),
                        Item::action(tl!("Natural Language to SQL"), "ai.nlq"),
                        Item::action(tl!("Find Duplicates"), "ai.dedupe"),
                        Item::action(tl!("Schema & Index Advisor"), "ai.advisor"),
                        Item::action(tl!("Hybrid Search (BM25 + vectors)"), "rag.search"),
                        Item::sep(),
                        Item::action(tl!("Check Table Churn"), "alerts.churn"),
                        Item::action(tl!("Check Disk & WAL Space"), "alerts.disk"),
                    ],
                )
                .id("commands"),
            ],
            window,
            theme: self.skin_menu(),
            language,
            help: vec![Item::action(
                tl!("User Guide..."),
                "databasecraft.user_guide",
            )],
        }
    }

    fn menu_action(&mut self, id: &str, f: &mut Frame) {
        if self.skin.apply_menu_action(id) {
            return;
        }
        if id == "databasecraft.user_guide" {
            open_user_guide_external(&databasecraft_user_guide_url());
            return;
        }
        if let Some(name) = id.strip_prefix("seed:") {
            self.seed_preset(name);
            f.goto(view_of(self.active_tab));
            return;
        }
        if let Some(target) = id.strip_prefix("export:") {
            if let Some(t) = tools::parse_target(target) {
                self.export_to(t, f);
            }
            return;
        }
        if let Some(d) = id.strip_prefix("density:") {
            self.canvas_density = match d {
                "compact" => CanvasDensity::Compact,
                "relaxed" => CanvasDensity::Relaxed,
                _ => CanvasDensity::Standard,
            };
            return;
        }
        if id == "auto" || Lang::ALL.iter().any(|l| l.code() == id) {
            self.locale = id.to_string();
            if let Err(e) = save_locale(id) {
                f.toast(
                    tlf!("Language not saved: {error}", "error" => e),
                    Tone::Warn,
                );
            }
            return;
        }
        match id {
            "db.new_memory" => {
                if let Err(msg) = self.new_in_memory_database() {
                    f.toast(msg, Tone::Danger);
                }
            }
            "db.new_file" => self.dialog_new_database_file(),
            "db.connect_pg" => self.pg_dialog_open = true,
            "db.connections" => self.go(ActiveTab::Connections, f),
            "db.export_csv" => self.dialog_export_query_csv(),
            "db.import" => self.import_dialog_open = true,
            "db.import_access" => self.access.open = true,
            "db.access_report" => self.show_access_report(),
            "db.save_copy" => self.dialog_save_copy_as(),
            "db.vacuum" => {
                let _ = self
                    .runtime
                    .block_on(dispatch(Command::Vacuum, &self.store));
                self.status_message = tl!("Database vacuumed and defragmented");
            }
            "db.repair" => {
                self.run_diagnostics();
                self.go(ActiveTab::Doctor, f);
            }
            "canvas.fields" => {
                self.canvas_field_selector_open = true;
                self.go(ActiveTab::Canvas, f);
            }
            "canvas.sql_drawer" => self.canvas_show_sql_drawer = !self.canvas_show_sql_drawer,
            "canvas.reset_widths" => self.reset_column_widths(),
            "canvas.compile" => match self.canvas_spec.as_ref().map(CanvasCompiler::compile_sql) {
                Some(Ok(sql)) => {
                    self.sql_query = sql;
                    self.status_message = tl!("Canvas compiled to SQL in the console");
                    self.go(ActiveTab::Query, f);
                }
                Some(Err(e)) => f.toast(said(&e.to_string()), Tone::Danger),
                None => f.toast(tl!("Open a table on the canvas first"), Tone::Warn),
            },
            "canvas.save_as" => {
                if self.canvas_spec.is_some() {
                    self.save_perspective_open = true;
                    self.go(ActiveTab::Canvas, f);
                } else {
                    f.toast(tl!("Open a table on the canvas first"), Tone::Warn);
                }
            }
            "rag.insert" => self.go(ActiveTab::Rag, f),
            "rag.search" => {
                self.run_rag_search();
                self.go(ActiveTab::Rag, f);
            }
            "ai.synthetic" | "ai.nlq" | "ai.dedupe" | "ai.advisor" => {
                self.ai_subtab = match id {
                    "ai.synthetic" => AiSubTab::Synthetic,
                    "ai.dedupe" => AiSubTab::Dedupe,
                    "ai.advisor" => AiSubTab::Advisor,
                    _ => AiSubTab::Nlq,
                };
                if id == "ai.advisor" {
                    self.run_advisor();
                }
                self.go(ActiveTab::AiWorkflows, f);
            }
            "alerts.churn" => self.go(ActiveTab::Alerts, f),
            "alerts.disk" => {
                let check = self
                    .runtime
                    .block_on(dispatch(Command::WatchdogCheck, &self.store));
                self.watchdog_last_check = Some(check);
                self.go(ActiveTab::Alerts, f);
            }
            "chat.toggle" => self.chat.open = !self.chat.open,
            _ => {}
        }
    }

    fn undo_label(&self) -> Option<String> {
        (!self.cell_undo_stack.is_empty()).then(|| tl!("cell edit"))
    }

    fn redo_label(&self) -> Option<String> {
        (!self.cell_redo_stack.is_empty()).then(|| tl!("cell edit"))
    }

    fn undo(&mut self) -> Result<String, String> {
        if self.cell_undo_stack.is_empty() {
            return Err(tl!("Nothing to undo"));
        }
        self.undo_cell_mutation();
        Ok(self.status_message.clone())
    }

    fn redo(&mut self) -> Result<String, String> {
        if self.cell_redo_stack.is_empty() {
            return Err(tl!("Nothing to redo"));
        }
        self.redo_cell_mutation();
        Ok(self.status_message.clone())
    }

    fn copy_text(&self, _view: usize) -> Option<String> {
        self.selected_cell
            .as_ref()
            .map(|(_, _, value)| value.clone())
    }

    /// File > Save: every cell edit is written at once; Save keeps the
    /// current canvas as a named perspective.
    fn save(&mut self) -> Result<String, String> {
        self.save_perspective_snapshot();
        Ok(self.status_message.clone())
    }

    /// File > Close: close the open perspective.
    fn close(&mut self) {
        self.canvas_spec = None;
        self.canvas_result = None;
        self.active_perspective_name = None;
        self.status_message = tl!("Perspective closed");
    }

    fn preferences_view(&self) -> Option<usize> {
        Some(view_of(ActiveTab::Settings))
    }

    fn info(&self) -> AppInfo {
        AppInfo {
            name: "DatabaseCraft".to_string(),
            version: APP_VERSION.to_string(),
            description: tl!("Pure-Rust relational database workbench: relational canvas, SQL and natural-language console, schema tools, RAG, watchdog and cross-craft exports."),
            license: "MIT OR Apache-2.0".to_string(),
            repository: "https://github.com/sandraschi/databasecraft".to_string(),
            commit: option_env!("DATABASECRAFT_COMMIT").unwrap_or("unknown").to_string(),
            built: option_env!("DATABASECRAFT_BUILT").unwrap_or("unknown").to_string(),
            safety: tl!("No unsafe code in the window; no unwrap, expect or panic outside tests."),
            third_party: Vec::new(),
        }
    }

    fn docs(&self) -> Vec<Doc> {
        let doc = |title: &str, path: &str, text: &'static str| {
            Doc::embedded(title, PathBuf::from(path), text)
        };
        vec![
            doc("HELP.md", "HELP.md", help_text(self.loc())),
            doc("README.md", "README.md", include_str!("../../../README.md")),
            doc(
                "docs/PRD.md",
                "docs/PRD.md",
                include_str!("../../../docs/PRD.md"),
            ),
            doc(
                "docs/TIERED_PLAN.md",
                "docs/TIERED_PLAN.md",
                include_str!("../../../docs/TIERED_PLAN.md"),
            ),
            doc(
                "docs/TOOLS.md",
                "docs/TOOLS.md",
                include_str!("../../../docs/TOOLS.md"),
            ),
            doc(
                "docs/CFO_RELATIONAL_CANVAS.md",
                "docs/CFO_RELATIONAL_CANVAS.md",
                include_str!("../../../docs/CFO_RELATIONAL_CANVAS.md"),
            ),
            doc(
                "docs/CTO_RESIDENT_WATCHDOG.md",
                "docs/CTO_RESIDENT_WATCHDOG.md",
                include_str!("../../../docs/CTO_RESIDENT_WATCHDOG.md"),
            ),
            doc(
                "docs/gaps.md",
                "docs/gaps.md",
                include_str!("../../../docs/gaps.md"),
            ),
            doc(
                "CHANGELOG.md",
                "CHANGELOG.md",
                include_str!("../../../CHANGELOG.md"),
            ),
        ]
    }

    fn help_md(&self) -> Option<&'static str> {
        Some(help_text(self.loc()))
    }

    fn help_skills(&self) -> Vec<Doc> {
        databasecraft_core::skills::SKILLS
            .iter()
            .map(|s| {
                Doc::embedded(
                    s.name,
                    PathBuf::from(format!("skills/{}/SKILL.md", s.name)),
                    s.body,
                )
            })
            .collect()
    }
}

fn databasecraft_user_guide_url() -> String {
    if let Ok(exe) = std::env::current_exe() {
        let mut dir = exe.parent();
        for _ in 0..4 {
            if let Some(d) = dir {
                let candidate = d.join("docs").join("guide").join("index.md");
                if candidate.is_file() {
                    let normalized = candidate.to_string_lossy().replace('\\', "/");
                    return format!("file:///{normalized}");
                }
                dir = d.parent();
            } else {
                break;
            }
        }
    }
    "https://github.com/sandraschi/databasecraft/blob/main/docs/guide/index.md".to_string()
}

fn open_user_guide_external(url: &str) {
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}
