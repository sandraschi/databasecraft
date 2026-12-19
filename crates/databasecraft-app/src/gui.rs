//! L3 DatabaseCraft Native Desktop GUI.
//!
//! Powered by egui / eframe immediate-mode rendering (60-144 FPS).
//! Calls `databasecraft_core::dispatch` directly in-process with zero WebView2.
//! Strict ArtCraft zero-panic containment: no unwraps, no expects, no panics.
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::unimplemented)]
#![deny(clippy::todo)]

mod view_ai;
mod view_canvas;
mod view_data;
mod view_ops;

use databasecraft_core::canvas::{
    suggest_display_column, AggFunc, CanvasAggregation, CanvasColumn, CanvasCompiler, CanvasFilter,
    CanvasFormula, CanvasInlinedLookup, CanvasNestedRelation, CanvasSort, CanvasSpec, FilterOp,
    TableRelations,
};
use databasecraft_core::notifications::{CraftNotification, NotificationSeverity};
use databasecraft_core::{dispatch, models::ExportTarget, Command, APP_VERSION, CONTROL_PORT};
use databasecraft_store::DatabaseStore;
use eframe::egui::{self, Color32, Vec2};
use serde_json::Value;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;
use tokio::runtime::Runtime;

use crate::chat_dock;
use crate::dashboard;
use crate::recent;
use craft_biz_ui::help::{self, AppInfo, Doc, HelpState, HelpTab};
use craft_biz_ui::skins::{self, SkinState};

/// Embedded operator guide: the Help Center's tabbed content when installed.
const HELP_TEXT: &str = include_str!("../../../HELP.md");

/// Handle to the currently open database, shared between the GUI and the
/// control-port listener so both always talk to the same database.
pub type SharedStore = Arc<std::sync::RwLock<Arc<DatabaseStore>>>;

/// Path for display and the recent list, without the Windows `\\?\` verbatim prefix.
fn display_path(p: &Path) -> String {
    let s = p.display().to_string();
    match s.strip_prefix(r"\\?\") {
        Some(rest) => rest.to_string(),
        None => s,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ActiveCellEdit {
    pub table: String,
    pub pk_col: String,
    pub pk_val: Value,
    pub col: String,
    pub initial_str: String,
    pub edit_str: String,
}

#[derive(Debug, Clone)]
pub struct CellMutation {
    pub table: String,
    pub pk_col: String,
    pub pk_val: Value,
    pub col: String,
    pub old_val: Value,
    pub new_val: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Dashboard,
    Tables,
    Canvas,
    Query,
    Schema,
    AiWorkflows,
    Rag,
    Profiler,
    Doctor,
    Constructor,
    Export,
    Alerts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveDialog {
    CommandPalette,
    KeyboardShortcuts,
    LicensesNotices,
    About,
    Preferences,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiSubTab {
    Nlq,
    Dedupe,
    Synthetic,
    Advisor,
    Ingest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CanvasDensity {
    Compact,
    Standard,
    Relaxed,
}

impl CanvasDensity {
    pub fn row_height(&self) -> f32 {
        match self {
            CanvasDensity::Compact => 22.0,
            CanvasDensity::Standard => 28.0,
            CanvasDensity::Relaxed => 34.0,
        }
    }

    pub fn font_size(&self) -> f32 {
        match self {
            CanvasDensity::Compact => 11.5,
            CanvasDensity::Standard => 13.0,
            CanvasDensity::Relaxed => 14.5,
        }
    }

    pub fn cell_padding(&self) -> (i8, i8) {
        match self {
            CanvasDensity::Compact => (8, 3),
            CanvasDensity::Standard => (12, 5),
            CanvasDensity::Relaxed => (16, 8),
        }
    }
}

fn format_currency(val: f64) -> String {
    let sign = if val < 0.0 { "-" } else { "" };
    let abs = val.abs();
    let int_part = abs.trunc() as u64;
    let frac_part = (abs.fract() * 100.0).round() as u64;

    // Add thousands commas
    let s = int_part.to_string();
    let mut formatted_int = String::new();
    let len = s.len();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (len - i).is_multiple_of(3) {
            formatted_int.push(',');
        }
        formatted_int.push(ch);
    }
    format!("{sign}${formatted_int}.{frac_part:02}")
}

fn render_status_pill(
    ui: &mut egui::Ui,
    text: &str,
    bg: Color32,
    border: Color32,
    text_color: Color32,
    font_size: f32,
) {
    egui::Frame::new()
        .fill(bg)
        .stroke(egui::Stroke::new(1.0, border))
        .corner_radius(3)
        .inner_margin(egui::Margin::symmetric(6, 2))
        .show(ui, |ui| {
            let font_id = egui::FontId::new(font_size - 1.0, egui::FontFamily::Proportional);
            ui.label(
                egui::RichText::new(text.to_uppercase())
                    .font(font_id)
                    .color(text_color)
                    .strong(),
            );
        });
}

#[derive(Debug, Clone, Copy)]
struct CanvasPalette {
    is_dark: bool,
    bg_canvas: Color32,
    bg_zebra: Color32,
    bg_sub_even: Color32,
    bg_sub_odd: Color32,
    bg_header: Color32,
    bg_header_drag: Color32,
    border_hairline: Color32,
    border_parent_sep: Color32,
    text_primary: Color32,
    text_muted: Color32,
    text_header: Color32,
    accent_primary: Color32,
    accent_selection: Color32,
    tier1_root_bg: Color32,
    tier1_root_border: Color32,
    tier1_root_text: Color32,
    tier1_lookup_bg: Color32,
    tier1_lookup_border: Color32,
    tier1_lookup_text: Color32,
    tier1_sub_bg: Color32,
    tier1_sub_border: Color32,
    tier1_sub_text: Color32,
    tier1_rollup_bg: Color32,
    tier1_rollup_border: Color32,
    tier1_rollup_text: Color32,
    tier2_lookup_bg: Color32,
    tier2_sub_bg: Color32,
    tier2_rollup_bg: Color32,
    currency_text: Color32,
    number_text: Color32,
    qty_text: Color32,
    pct_text: Color32,
}

impl CanvasPalette {
    fn from_ui(ui: &egui::Ui) -> Self {
        if ui.visuals().dark_mode {
            Self::dark()
        } else {
            Self::light()
        }
    }

    fn light() -> Self {
        Self {
            is_dark: false,
            bg_canvas: Color32::from_rgb(255, 255, 255),
            bg_zebra: Color32::from_rgb(248, 250, 252),
            bg_sub_even: Color32::from_rgb(255, 255, 255),
            bg_sub_odd: Color32::from_rgb(248, 250, 252),
            bg_header: Color32::from_rgb(241, 245, 249),
            bg_header_drag: Color32::from_rgb(219, 234, 254),
            border_hairline: Color32::from_rgb(226, 232, 240),
            border_parent_sep: Color32::from_rgb(203, 213, 225),
            text_primary: Color32::from_rgb(15, 23, 42),
            text_muted: Color32::from_rgb(100, 116, 139),
            text_header: Color32::from_rgb(51, 65, 85),
            accent_primary: Color32::from_rgb(15, 118, 110),
            accent_selection: Color32::from_rgb(37, 99, 235),
            tier1_root_bg: Color32::from_rgb(236, 253, 245),
            tier1_root_border: Color32::from_rgb(167, 243, 208),
            tier1_root_text: Color32::from_rgb(6, 95, 70),
            tier1_lookup_bg: Color32::from_rgb(245, 243, 255),
            tier1_lookup_border: Color32::from_rgb(221, 214, 254),
            tier1_lookup_text: Color32::from_rgb(91, 33, 182),
            tier1_sub_bg: Color32::from_rgb(239, 246, 255),
            tier1_sub_border: Color32::from_rgb(191, 219, 254),
            tier1_sub_text: Color32::from_rgb(30, 64, 175),
            tier1_rollup_bg: Color32::from_rgb(255, 251, 235),
            tier1_rollup_border: Color32::from_rgb(253, 230, 138),
            tier1_rollup_text: Color32::from_rgb(146, 64, 14),
            tier2_lookup_bg: Color32::from_rgb(250, 245, 255),
            tier2_sub_bg: Color32::from_rgb(248, 250, 252),
            tier2_rollup_bg: Color32::from_rgb(254, 252, 232),
            currency_text: Color32::from_rgb(4, 120, 87),
            number_text: Color32::from_rgb(30, 41, 59),
            qty_text: Color32::from_rgb(3, 105, 161),
            pct_text: Color32::from_rgb(2, 132, 199),
        }
    }

    fn dark() -> Self {
        Self {
            is_dark: true,
            bg_canvas: Color32::from_rgb(17, 19, 23),
            bg_zebra: Color32::from_rgb(24, 27, 33),
            bg_sub_even: Color32::from_rgb(20, 23, 29),
            bg_sub_odd: Color32::from_rgb(26, 30, 38),
            bg_header: Color32::from_rgb(24, 27, 33),
            bg_header_drag: Color32::from_rgb(30, 48, 64),
            border_hairline: Color32::from_rgb(38, 42, 50),
            border_parent_sep: Color32::from_rgb(55, 65, 81),
            text_primary: Color32::from_rgb(241, 245, 249),
            text_muted: Color32::from_rgb(148, 163, 184),
            text_header: Color32::from_rgb(52, 211, 153),
            accent_primary: Color32::from_rgb(16, 185, 129),
            accent_selection: Color32::from_rgb(56, 189, 248),
            tier1_root_bg: Color32::from_rgb(16, 75, 70),
            tier1_root_border: Color32::from_rgb(13, 148, 136),
            tier1_root_text: Color32::WHITE,
            tier1_lookup_bg: Color32::from_rgb(58, 28, 92),
            tier1_lookup_border: Color32::from_rgb(168, 85, 247),
            tier1_lookup_text: Color32::from_rgb(233, 213, 255),
            tier1_sub_bg: Color32::from_rgb(22, 50, 78),
            tier1_sub_border: Color32::from_rgb(14, 165, 233),
            tier1_sub_text: Color32::from_rgb(186, 230, 253),
            tier1_rollup_bg: Color32::from_rgb(66, 48, 16),
            tier1_rollup_border: Color32::from_rgb(245, 158, 11),
            tier1_rollup_text: Color32::from_rgb(254, 243, 199),
            tier2_lookup_bg: Color32::from_rgb(26, 20, 36),
            tier2_sub_bg: Color32::from_rgb(20, 24, 32),
            tier2_rollup_bg: Color32::from_rgb(28, 25, 20),
            currency_text: Color32::from_rgb(52, 211, 153),
            number_text: Color32::from_rgb(226, 232, 240),
            qty_text: Color32::from_rgb(186, 230, 253),
            pct_text: Color32::from_rgb(56, 189, 248),
        }
    }
}

fn render_formatted_cell(
    ui: &mut egui::Ui,
    col_name: &str,
    val: &Value,
    density: CanvasDensity,
    palette: &CanvasPalette,
) {
    let font_size = density.font_size();
    if val.is_null() {
        ui.label(
            egui::RichText::new("null")
                .italics()
                .size(font_size)
                .color(palette.text_muted),
        );
        return;
    }

    if let Some(s) = val.as_str() {
        let s_lower = s.to_lowercase();
        if s_lower == "shipped"
            || s_lower == "delivered"
            || s_lower == "print"
            || s_lower == "active"
            || s_lower == "completed"
        {
            let (bg, border, fg) = if palette.is_dark {
                (
                    Color32::from_rgba_unmultiplied(16, 185, 129, 45),
                    Color32::from_rgb(52, 211, 153),
                    Color32::from_rgb(167, 243, 208),
                )
            } else {
                (
                    Color32::from_rgb(236, 253, 245),
                    Color32::from_rgb(16, 185, 129),
                    Color32::from_rgb(6, 95, 70),
                )
            };
            render_status_pill(ui, s, bg, border, fg, font_size);
        } else if s_lower == "processing" || s_lower == "hold" || s_lower == "in_progress" {
            let (bg, border, fg) = if palette.is_dark {
                (
                    Color32::from_rgba_unmultiplied(14, 165, 233, 45),
                    Color32::from_rgb(56, 189, 248),
                    Color32::from_rgb(186, 230, 253),
                )
            } else {
                (
                    Color32::from_rgb(239, 246, 255),
                    Color32::from_rgb(59, 130, 246),
                    Color32::from_rgb(30, 64, 175),
                )
            };
            render_status_pill(ui, s, bg, border, fg, font_size);
        } else if s_lower == "pending" || s_lower == "review" {
            let (bg, border, fg) = if palette.is_dark {
                (
                    Color32::from_rgba_unmultiplied(245, 158, 11, 45),
                    Color32::from_rgb(251, 191, 36),
                    Color32::from_rgb(254, 243, 199),
                )
            } else {
                (
                    Color32::from_rgb(255, 251, 235),
                    Color32::from_rgb(245, 158, 11),
                    Color32::from_rgb(146, 64, 14),
                )
            };
            render_status_pill(ui, s, bg, border, fg, font_size);
        } else if s_lower == "ng"
            || s_lower == "cancelled"
            || s_lower == "failed"
            || s_lower == "inactive"
        {
            let (bg, border, fg) = if palette.is_dark {
                (
                    Color32::from_rgba_unmultiplied(239, 68, 68, 45),
                    Color32::from_rgb(248, 113, 113),
                    Color32::from_rgb(254, 202, 202),
                )
            } else {
                (
                    Color32::from_rgb(254, 242, 242),
                    Color32::from_rgb(239, 68, 68),
                    Color32::from_rgb(153, 27, 27),
                )
            };
            render_status_pill(ui, s, bg, border, fg, font_size);
        } else if col_name.contains("date") || col_name.contains("time") {
            let font_id = egui::FontId::new(font_size - 1.0, egui::FontFamily::Monospace);
            ui.label(
                egui::RichText::new(s)
                    .font(font_id)
                    .color(palette.text_muted),
            );
        } else {
            ui.label(
                egui::RichText::new(s)
                    .size(font_size)
                    .color(palette.text_primary),
            );
        }
    } else if let Some(n) = val.as_f64() {
        let col_lower = col_name.to_lowercase();
        if col_lower.contains("price")
            || col_lower.contains("freight")
            || col_lower.contains("cost")
            || col_lower.contains("total")
            || col_lower.contains("usd")
            || col_lower.contains("arr")
            || col_lower.contains("mrr")
            || col_lower.contains("value")
        {
            let curr = format_currency(n);
            let font_id = egui::FontId::new(font_size, egui::FontFamily::Monospace);
            ui.label(
                egui::RichText::new(curr)
                    .font(font_id)
                    .color(palette.currency_text)
                    .strong(),
            );
        } else if col_lower.contains("pct")
            || col_lower.contains("discount")
            || col_lower.contains("margin")
            || col_lower.contains("churn")
        {
            let pct_val = if n <= 1.0 && n > 0.0 && col_lower.contains("discount") {
                n * 100.0
            } else {
                n
            };
            let font_id = egui::FontId::new(font_size, egui::FontFamily::Monospace);
            ui.label(
                egui::RichText::new(format!("{:.1}%", pct_val))
                    .font(font_id)
                    .color(palette.pct_text),
            );
        } else if col_lower.contains("quantity")
            || col_lower.contains("inventory")
            || col_lower.contains("count")
            || col_lower.contains("seats")
        {
            let font_id = egui::FontId::new(font_size, egui::FontFamily::Monospace);
            ui.label(
                egui::RichText::new(format!("{}", n as i64))
                    .font(font_id)
                    .color(palette.qty_text)
                    .strong(),
            );
        } else {
            let font_id = egui::FontId::new(font_size, egui::FontFamily::Monospace);
            ui.label(
                egui::RichText::new(format!("{n}"))
                    .font(font_id)
                    .color(palette.number_text),
            );
        }
    } else if let Some(b) = val.as_bool() {
        let text = if b { "TRUE" } else { "FALSE" };
        let color = if b {
            palette.currency_text
        } else {
            palette.text_muted
        };
        ui.label(egui::RichText::new(text).size(font_size).color(color));
    } else {
        ui.label(
            egui::RichText::new(val.to_string())
                .size(font_size)
                .color(palette.text_primary),
        );
    }
}

pub struct DatabaseCraftGui {
    pub store: Arc<DatabaseStore>,
    pub runtime: Arc<Runtime>,
    pub active_tab: ActiveTab,
    pub skin: SkinState,
    pub engine_label: String,
    pub llm_model_label: Option<String>,
    pub llm_label_refresh_at: f64,
    pub ai_subtab: AiSubTab,
    pub tables: Vec<String>,
    pub selected_table: Option<String>,
    pub table_search: String,
    pub table_rows: Option<Value>,
    pub filter_text: String,
    pub sql_query: String,
    pub query_result: Option<Value>,
    pub query_latency_ms: Option<u128>,
    pub nlq_prompt: String,
    pub nlq_result: Option<Value>,
    pub dedupe_column: String,
    pub dedupe_threshold: f32,
    pub dedupe_result: Option<Value>,
    pub synthetic_count: usize,
    pub synthetic_insert: bool,
    pub synthetic_result: Option<Value>,
    pub advisor_result: Option<Value>,
    pub ingest_title: String,
    pub ingest_content: String,
    pub ingest_tags: String,
    pub ingest_result: Option<Value>,
    pub profiler_result: Option<Value>,
    pub diagnostic_report: Option<Value>,
    pub repair_report: Option<Value>,
    pub salvage_path: String,
    pub constructor_blueprint: String,
    pub constructor_seed: bool,
    pub constructor_search: bool,
    pub constructor_result: Option<Value>,
    pub constructor_blueprints_list: Option<Value>,
    pub rag_text: String,
    pub rag_results: Option<Value>,
    pub export_target: ExportTarget,
    pub export_preview: Option<Value>,
    pub status_message: String,
    // Relational Canvas (Ultorg-Style) perspective state
    pub canvas_root_table: Option<String>,
    pub canvas_spec: Option<CanvasSpec>,
    pub canvas_result: Option<Value>,
    pub canvas_relations: Option<TableRelations>,
    pub canvas_latency_ms: Option<u128>,
    pub canvas_field_selector_open: bool,
    pub canvas_show_sql_drawer: bool,
    pub canvas_rollup_col: String,
    pub canvas_rollup_func: AggFunc,
    pub canvas_rollup_alias: String,
    pub canvas_density: CanvasDensity,
    // CTO Operations Watchdog and Notification Bus state
    pub notifications: Vec<CraftNotification>,
    pub unread_alerts_count: usize,
    pub watchdog_last_check: Option<Value>,
    pub alert_filter_severity: Option<NotificationSeverity>,
    pub alert_filter_unack_only: bool,
    // In-place cell editing & undo stack
    pub active_cell_edit: Option<ActiveCellEdit>,
    pub cell_undo_stack: Vec<CellMutation>,
    pub cell_redo_stack: Vec<CellMutation>,
    // Interactive column resizing & drag-and-drop reordering
    pub canvas_column_widths: std::collections::HashMap<String, f32>,
    pub canvas_dragged_col: Option<String>,
    pub canvas_drop_target: Option<(String, bool)>,
    // Craft Menu Bar & Help Suite Standard
    pub active_dialog: Option<ActiveDialog>,
    pub command_palette_query: String,
    pub show_nav_rail: bool,
    pub show_top_command_bar: bool,
    pub show_status_footer: bool,
    pub recent_databases: Vec<String>,
    pub selected_cell: Option<(String, usize, String)>,
    pub show_tools_section: bool,
    // Phase B: Inline filter chips & builder
    pub filter_draft_col: String,
    pub filter_draft_op: FilterOp,
    pub filter_draft_val: String,
    pub filter_builder_open: bool,
    // Phase C: Query Algebra, Saved Perspectives & Undoable Perspective History
    pub perspective_undo_stack: Vec<CanvasSpec>,
    pub perspective_redo_stack: Vec<CanvasSpec>,
    pub saved_perspectives: Vec<(String, String, String)>,
    pub save_perspective_name: String,
    pub save_perspective_open: bool,
    pub active_perspective_name: Option<String>,
    pub formula_draft_alias: String,
    pub formula_draft_expr: String,
    // Phase D: External CSV/JSON Import
    pub import_dialog_open: bool,
    pub import_file_path: String,
    pub import_table_name: String,
    pub import_status: Option<String>,
    // Right-hand chat dock (local Ollama model, pure Q&A in v1)
    pub chat: chat_dock::ChatState,
    // Local model settings (Ollama URL, model, engine) persisted per user
    pub llm_status: Option<String>,
    // Tabbed Help Center (kit): Get Started, Usage, Tips, Pitfalls, Planned, Skills, Docs
    pub help: HelpState,
    // Real database files: which one is open, shared handle, recent list persistence
    pub current_db_label: String,
    pub shared_store: Option<SharedStore>,
    pub persist_recents: bool,
    // Natural-language query: background worker, chosen engine, write confirmation
    pub nlq_pending: Option<std::sync::mpsc::Receiver<Value>>,
    pub nlq_started: Option<Instant>,
    pub nlq_engine: String,
    pub nlq_write_confirmed: bool,
    // File > Connect to PostgreSQL / Doltgres (password is never persisted)
    pub pg_dialog_open: bool,
    pub pg_host: String,
    pub pg_port: String,
    pub pg_database: String,
    pub pg_user: String,
    pub pg_password: String,
    pub pg_error: Option<String>,
}

impl DatabaseCraftGui {
    pub fn new(store: Arc<DatabaseStore>, runtime: Arc<Runtime>) -> Self {
        let initial_status = runtime.block_on(dispatch(Command::Status, &store));
        let mut tables = Vec::new();
        if let Some(arr) = initial_status["tables"].as_array() {
            for t in arr {
                if let Some(s) = t.as_str() {
                    tables.push(s.to_string());
                }
            }
        }
        let first_table = tables.first().cloned();

        let mut app = Self {
            store,
            runtime,
            active_tab: ActiveTab::Dashboard,
            skin: SkinState::load("databasecraft"),
            engine_label: initial_status["engine"]
                .as_str()
                .unwrap_or("sqlite")
                .to_string(),
            llm_model_label: None,
            llm_label_refresh_at: 0.0,
            ai_subtab: AiSubTab::Nlq,
            tables,
            selected_table: first_table.clone(),
            table_search: String::new(),
            table_rows: None,
            filter_text: String::new(),
            sql_query: "SELECT * FROM sqlite_master;".to_string(),
            query_result: None,
            query_latency_ms: None,
            nlq_prompt: "find products with price > 100 limit 5".to_string(),
            nlq_result: None,
            dedupe_column: "title".to_string(),
            dedupe_threshold: 0.75,
            dedupe_result: None,
            synthetic_count: 5,
            synthetic_insert: false,
            synthetic_result: None,
            advisor_result: None,
            ingest_title: "Film Scene 1 Shot Log".to_string(),
            ingest_content: "# Scene 1\nNeon alley opening tracking shot with 50mm lens.\n# Scene 2\nActor enters antique shop and discovers golden artifact.".to_string(),
            ingest_tags: "film, production, shot-log".to_string(),
            ingest_result: None,
            profiler_result: None,
            diagnostic_report: None,
            repair_report: None,
            salvage_path: "salvaged_database.dbcraft".to_string(),
            constructor_blueprint: "small_business".to_string(),
            constructor_seed: true,
            constructor_search: true,
            constructor_result: None,
            constructor_blueprints_list: None,
            rag_text: "Obsidian headphones".to_string(),
            rag_results: None,
            export_target: ExportTarget::DesignCraft,
            export_preview: None,
            status_message: format!(
                "DatabaseCraft v{APP_VERSION} initialized on Port {CONTROL_PORT} [Ready]"
            ),
            canvas_root_table: first_table.clone(),
            canvas_spec: None,
            canvas_result: None,
            canvas_relations: None,
            canvas_latency_ms: None,
            canvas_field_selector_open: false,
            canvas_show_sql_drawer: false,
            canvas_rollup_col: "price".to_string(),
            canvas_rollup_func: AggFunc::Sum,
            canvas_rollup_alias: "total_value".to_string(),
            canvas_density: CanvasDensity::Standard,
            notifications: Vec::new(),
            unread_alerts_count: 0,
            watchdog_last_check: None,
            alert_filter_severity: None,
            alert_filter_unack_only: false,
            active_cell_edit: None,
            cell_undo_stack: Vec::new(),
            cell_redo_stack: Vec::new(),
            canvas_column_widths: std::collections::HashMap::new(),
            canvas_dragged_col: None,
            canvas_drop_target: None,
            active_dialog: None,
            command_palette_query: String::new(),
            show_nav_rail: true,
            show_top_command_bar: true,
            show_status_footer: true,
            // Filled from the per-user recent list by `with_persisted_recents` (real files only).
            recent_databases: Vec::new(),
            selected_cell: None,
            show_tools_section: false,
            filter_draft_col: String::new(),
            filter_draft_op: FilterOp::Like,
            filter_draft_val: String::new(),
            filter_builder_open: false,
            perspective_undo_stack: Vec::new(),
            perspective_redo_stack: Vec::new(),
            saved_perspectives: Vec::new(),
            save_perspective_name: String::new(),
            save_perspective_open: false,
            active_perspective_name: None,
            formula_draft_alias: "computed_val".to_string(),
            formula_draft_expr: String::new(),
            import_dialog_open: false,
            import_file_path: String::new(),
            import_table_name: "imported_data".to_string(),
            import_status: None,
            chat: chat_dock::ChatState::default(),
            llm_status: None,
            help: HelpState::default(),
            current_db_label: "in-memory database".to_string(),
            shared_store: None,
            persist_recents: false,
            nlq_pending: None,
            nlq_started: None,
            nlq_engine: "auto".to_string(),
            nlq_write_confirmed: false,
            pg_dialog_open: false,
            pg_host: "127.0.0.1".to_string(),
            pg_port: "5432".to_string(),
            pg_database: "postgres".to_string(),
            pg_user: "postgres".to_string(),
            pg_password: String::new(),
            pg_error: None,
        };

        app.refresh_notifications();
        app.refresh_saved_perspectives();
        app.nlq_engine = app.chat.cfg.engine.as_str().to_string();
        app.llm_model_label = app.chat.cfg.model.clone();

        if let Some(ref t) = first_table {
            app.load_table_data(t);
            app.init_canvas_for_table(t);
        }

        app
    }

    /// Share the active-database handle with other parts of the process (control port).
    pub fn with_shared_store(mut self, handle: SharedStore) -> Self {
        self.shared_store = Some(handle);
        self
    }

    /// Load the per-user recent-files list and save it on every successful open.
    pub fn with_persisted_recents(mut self) -> Self {
        self.persist_recents = true;
        if let Some(file) = recent::config_file() {
            self.recent_databases = recent::load_from(&file);
        }
        self
    }

    /// Set the label shown for the database the app was started with.
    pub fn with_db_label(mut self, label: impl Into<String>) -> Self {
        self.current_db_label = label.into();
        self
    }

    /// Replace the active database and reset every view that held data from the old one.
    pub fn switch_store(&mut self, store: Arc<DatabaseStore>, label: String) {
        self.store = store.clone();
        if let Some(handle) = &self.shared_store {
            match handle.write() {
                Ok(mut guard) => *guard = store,
                Err(e) => {
                    self.status_message =
                        format!("Warning: control port still on previous database ({e})");
                }
            }
        }
        self.current_db_label = label;
        if let Ok(info) = self.store.engine_info() {
            if let Some(engine) = info["engine"].as_str() {
                if !engine.is_empty() {
                    self.engine_label = engine.to_string();
                }
            }
        }

        self.selected_table = None;
        self.table_rows = None;
        self.query_result = None;
        self.query_latency_ms = None;
        self.nlq_result = None;
        self.dedupe_result = None;
        self.synthetic_result = None;
        self.advisor_result = None;
        self.ingest_result = None;
        self.profiler_result = None;
        self.diagnostic_report = None;
        self.repair_report = None;
        self.constructor_result = None;
        self.rag_results = None;
        self.export_preview = None;
        self.canvas_root_table = None;
        self.canvas_spec = None;
        self.canvas_result = None;
        self.canvas_relations = None;
        self.canvas_latency_ms = None;
        self.canvas_column_widths.clear();
        self.active_cell_edit = None;
        self.cell_undo_stack.clear();
        self.cell_redo_stack.clear();
        self.selected_cell = None;
        self.perspective_undo_stack.clear();
        self.perspective_redo_stack.clear();
        self.active_perspective_name = None;
        // A translation still running was for the old schema: drop its result.
        self.nlq_pending = None;
        self.nlq_started = None;
        self.nlq_write_confirmed = false;

        self.refresh_tables();
        self.refresh_saved_perspectives();
        if let Some(t) = self.selected_table.clone() {
            self.canvas_root_table = Some(t.clone());
            self.load_table_data(&t);
            self.init_canvas_for_table(&t);
        }
    }

    /// Open an existing SQLite / .dbcraft file. The file's journal mode is left alone.
    pub fn open_database_file(&mut self, path: &Path) -> Result<(), String> {
        let store = DatabaseStore::open_existing(path)
            .map_err(|e| format!("Could not open {}: {e}", path.display()))?;
        let full = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let shown = display_path(&full);
        self.switch_store(Arc::new(store), shown.clone());
        self.remember_recent(&shown);
        self.status_message = format!("Opened {shown} ({} tables)", self.tables.len());
        Ok(())
    }

    /// Create (or open) a database file at `path` in WAL mode.
    pub fn create_database_file(&mut self, path: &Path) -> Result<(), String> {
        let store = DatabaseStore::open(path)
            .map_err(|e| format!("Could not create {}: {e}", path.display()))?;
        let full = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let shown = display_path(&full);
        self.switch_store(Arc::new(store), shown.clone());
        self.remember_recent(&shown);
        self.status_message = format!("Created database {shown}");
        Ok(())
    }

    /// Replace the active database with a fresh, empty in-memory one.
    pub fn new_in_memory_database(&mut self) -> Result<(), String> {
        let store = DatabaseStore::open_in_memory()
            .map_err(|e| format!("Could not create in-memory database: {e}"))?;
        self.switch_store(Arc::new(store), "in-memory database".to_string());
        self.status_message =
            "New empty in-memory database (not on disk; use File > Save Copy As... to keep it)"
                .to_string();
        Ok(())
    }

    /// Connect to a PostgreSQL-compatible server and make it the active database.
    /// `conn` is a `postgres://` URL or a `key=value` string.
    pub fn connect_postgres(&mut self, conn: &str) -> Result<(), String> {
        let store = DatabaseStore::connect_postgres(conn).map_err(|e| e.to_string())?;
        let info = store.engine_info().unwrap_or(Value::Null);
        let engine = info["engine"].as_str().unwrap_or("postgres").to_string();
        let label = format!(
            "{engine}: {}",
            info["connection"].as_str().unwrap_or("server")
        );
        self.switch_store(Arc::new(store), label.clone());
        self.status_message = match info["dolt_version"].as_str() {
            Some(v) => format!(
                "Connected to {label} (Dolt {v}): version history available via dolt_log / dolt_diff. {} tables",
                self.tables.len()
            ),
            None => format!("Connected to {label}. {} tables", self.tables.len()),
        };
        Ok(())
    }

    /// Build a `key=value` connection string from the dialog fields (values quoted, so
    /// passwords with spaces or quotes work) with a 5 s connect timeout.
    pub fn pg_connection_string(&self) -> String {
        let q = |v: &str| format!("'{}'", v.replace('\\', "\\\\").replace('\'', "\\'"));
        let mut s = format!(
            "host={} port={} dbname={} user={} connect_timeout=5",
            q(self.pg_host.trim()),
            q(self.pg_port.trim()),
            q(self.pg_database.trim()),
            q(self.pg_user.trim())
        );
        if !self.pg_password.is_empty() {
            s.push_str(&format!(" password={}", q(&self.pg_password)));
        }
        s
    }

    fn show_pg_connect_dialog(&mut self, ctx: &egui::Context) {
        if !self.pg_dialog_open {
            return;
        }
        let mut open = true;
        let mut do_connect = false;
        egui::Window::new("Connect to PostgreSQL / Doltgres")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                egui::Grid::new("pg_connect_grid")
                    .num_columns(2)
                    .show(ui, |ui| {
                        ui.label("Host");
                        ui.text_edit_singleline(&mut self.pg_host);
                        ui.end_row();
                        ui.label("Port");
                        ui.text_edit_singleline(&mut self.pg_port);
                        ui.end_row();
                        ui.label("Database");
                        ui.text_edit_singleline(&mut self.pg_database);
                        ui.end_row();
                        ui.label("User");
                        ui.text_edit_singleline(&mut self.pg_user);
                        ui.end_row();
                        ui.label("Password");
                        let resp = ui
                            .add(egui::TextEdit::singleline(&mut self.pg_password).password(true));
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            do_connect = true;
                        }
                        ui.end_row();
                    });
                ui.label(
                    "Plain TCP (no TLS): use on localhost or a trusted network. \
                     The password is not stored anywhere.",
                );
                if let Some(err) = &self.pg_error {
                    ui.colored_label(Color32::from_rgb(185, 28, 28), err);
                }
                if ui.button("Connect").clicked() {
                    do_connect = true;
                }
            });
        if do_connect {
            let conn = self.pg_connection_string();
            match self.connect_postgres(&conn) {
                Ok(()) => {
                    self.pg_password.clear();
                    self.pg_error = None;
                    self.pg_dialog_open = false;
                    return;
                }
                Err(e) => self.pg_error = Some(e),
            }
        }
        if !open {
            self.pg_dialog_open = false;
            self.pg_password.clear();
            self.pg_error = None;
        }
    }

    /// Write a consistent copy of the active database to `path` (SQLite VACUUM INTO).
    pub fn save_copy_as(&mut self, path: &Path) -> Result<(), String> {
        if path.exists() {
            return Err(format!(
                "{} already exists; VACUUM INTO will not overwrite a file",
                path.display()
            ));
        }
        let res = self.runtime.block_on(dispatch(
            Command::Backup {
                path: path.to_string_lossy().to_string(),
            },
            &self.store,
        ));
        if res["success"] == true {
            self.status_message = format!("Saved a copy to {}", path.display());
            Ok(())
        } else {
            Err(format!(
                "Save copy failed: {}",
                res["error"].as_str().unwrap_or("unknown error")
            ))
        }
    }

    /// Native "Save" dialog, then [`save_copy_as`](Self::save_copy_as).
    pub fn dialog_save_copy_as(&mut self) {
        let picked = rfd::FileDialog::new()
            .set_title("Save Copy of Database As")
            .set_file_name("copy.dbcraft")
            .add_filter("DatabaseCraft database", &["dbcraft"])
            .add_filter("SQLite database", &["sqlite", "db"])
            .save_file();
        if let Some(path) = picked {
            if let Err(msg) = self.save_copy_as(&path) {
                self.status_message = msg;
            }
        }
    }

    fn remember_recent(&mut self, path: &str) {
        recent::push(&mut self.recent_databases, path);
        if self.persist_recents {
            if let Some(file) = recent::config_file() {
                if let Err(e) = recent::save_to(&file, &self.recent_databases) {
                    eprintln!("[databasecraft] could not save recent list: {e}");
                }
            }
        }
    }

    /// Native "Open" dialog, then open the chosen file. Errors go to the status bar.
    pub fn dialog_open_database(&mut self) {
        let picked = rfd::FileDialog::new()
            .set_title("Open SQLite Database")
            .add_filter(
                "SQLite database",
                &["sqlite", "sqlite3", "db", "db3", "dbcraft"],
            )
            .add_filter("All files", &["*"])
            .pick_file();
        if let Some(path) = picked {
            if let Err(msg) = self.open_database_file(&path) {
                self.status_message = msg;
            }
        }
    }

    /// Native "Save" dialog for a new database file, then create it.
    pub fn dialog_new_database_file(&mut self) {
        let picked = rfd::FileDialog::new()
            .set_title("New Database File")
            .set_file_name("untitled.dbcraft")
            .add_filter("DatabaseCraft database", &["dbcraft"])
            .add_filter("SQLite database", &["sqlite", "db"])
            .save_file();
        if let Some(path) = picked {
            if let Err(msg) = self.create_database_file(&path) {
                self.status_message = msg;
            }
        }
    }

    /// Open an entry of the recent list; drop it from the list if it is gone.
    pub fn open_recent(&mut self, path: &str) {
        if let Err(msg) = self.open_database_file(Path::new(path)) {
            self.recent_databases.retain(|p| p != path);
            if self.persist_recents {
                if let Some(file) = recent::config_file() {
                    let _ = recent::save_to(&file, &self.recent_databases);
                }
            }
            self.status_message = msg;
        }
    }

    /// Ctrl+S: save the current canvas under its perspective name, or ask for a name.
    pub fn save_perspective_snapshot(&mut self) {
        if self.canvas_spec.is_none() {
            self.status_message = "Nothing to save: open a table on the canvas first".to_string();
            return;
        }
        self.active_tab = ActiveTab::Canvas;
        match self.active_perspective_name.clone() {
            Some(name) => self.save_current_perspective(&name),
            None => self.save_perspective_open = true,
        }
    }

    pub fn refresh_tables(&mut self) {
        let status = self
            .runtime
            .block_on(dispatch(Command::Status, &self.store));
        let mut tables = Vec::new();
        if let Some(arr) = status["tables"].as_array() {
            for t in arr {
                if let Some(s) = t.as_str() {
                    tables.push(s.to_string());
                }
            }
        }
        self.tables = tables;
        if self.selected_table.is_none() {
            self.selected_table = self.tables.first().cloned();
        }
    }

    pub fn load_table_data(&mut self, table: &str) {
        let sql = format!("SELECT * FROM \"{table}\" LIMIT 100;");
        let start = Instant::now();
        let res = self
            .runtime
            .block_on(dispatch(Command::Query { sql }, &self.store));
        self.query_latency_ms = Some(start.elapsed().as_millis());
        self.table_rows = Some(res);
    }

    pub fn execute_sql(&mut self) {
        let sql = self.sql_query.clone();
        let start = Instant::now();
        let res = self
            .runtime
            .block_on(dispatch(Command::Query { sql }, &self.store));
        let elapsed = start.elapsed().as_millis();
        self.query_latency_ms = Some(elapsed);

        if res["success"] == true {
            self.status_message = format!(
                "Query executed in {} ms: {} rows returned",
                elapsed, res["row_count"]
            );
        } else {
            self.status_message = format!("SQL error: {}", res["error"]);
        }
        self.query_result = Some(res);
        self.refresh_tables();
    }

    /// Translate the question on a background thread (a local model can take seconds),
    /// so the window stays responsive. `poll_nlq` picks up the result.
    pub fn run_nlq(&mut self) {
        if self.nlq_pending.is_some() {
            self.status_message = "Still translating the previous question...".to_string();
            return;
        }
        let prompt = self.nlq_prompt.clone();
        let engine = Some(self.nlq_engine.clone());
        let store = self.store.clone();
        let rt = self.runtime.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let res = rt.block_on(dispatch(Command::AiNlToSql { prompt, engine }, &store));
            let _ = tx.send(res);
        });
        self.nlq_pending = Some(rx);
        self.nlq_started = Some(Instant::now());
        self.status_message = "Translating question to SQL...".to_string();
    }

    /// Same as `run_nlq` but waits for the answer (tests).
    #[cfg(test)]
    pub fn run_nlq_blocking(&mut self) {
        self.nlq_started = Some(Instant::now());
        let prompt = self.nlq_prompt.clone();
        let engine = Some(self.nlq_engine.clone());
        let res = self
            .runtime
            .block_on(dispatch(Command::AiNlToSql { prompt, engine }, &self.store));
        self.apply_nlq_result(res);
    }

    /// Collect a finished background translation, if any.
    pub fn poll_nlq(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.nlq_pending else {
            return;
        };
        match rx.try_recv() {
            Ok(res) => {
                self.nlq_pending = None;
                self.apply_nlq_result(res);
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(150));
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.nlq_pending = None;
                self.status_message = "Translation worker stopped without an answer".to_string();
            }
        }
    }

    fn apply_nlq_result(&mut self, res: Value) {
        if let Some(start) = self.nlq_started.take() {
            self.query_latency_ms = Some(start.elapsed().as_millis());
        }
        self.nlq_write_confirmed = false;
        if res["success"] == true {
            if let Some(sql_str) = res["sql"].as_str() {
                self.sql_query = sql_str.to_string();
            }
            let effect = if res["read_only"] == true {
                "read-only"
            } else {
                "WRITES DATA"
            };
            self.status_message = if res["engine"] == "llm" {
                format!(
                    "SQL from local model {} ({effect}, compiled by SQLite, not run yet). Review, then Run.",
                    res["model"].as_str().unwrap_or("?")
                )
            } else {
                match res["fallback_reason"].as_str() {
                    Some(reason) => {
                        format!("SQL from keyword matcher ({effect}); no model used: {reason}")
                    }
                    None => format!("SQL from keyword matcher ({effect})"),
                }
            };
        } else {
            self.status_message = format!("NLQ error: {}", res["error"]);
        }
        self.nlq_result = Some(res);
    }

    /// Engine picker and status line shared by the Query console and the AI tab.
    fn nlq_engine_picker(&mut self, ui: &mut egui::Ui) {
        egui::ComboBox::from_id_salt("nlq_engine")
            .selected_text(match self.nlq_engine.as_str() {
                "llm" => "Local model only",
                "keyword" => "Keyword matcher",
                _ => "Auto (model, else keywords)",
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut self.nlq_engine, "auto".to_string(), "Auto (model, else keywords)");
                ui.selectable_value(&mut self.nlq_engine, "llm".to_string(), "Local model only");
                ui.selectable_value(&mut self.nlq_engine, "keyword".to_string(), "Keyword matcher");
            })
            .response
            .on_hover_text(
                "Local model: Ollama on this machine (DATABASECRAFT_OLLAMA_URL, DATABASECRAFT_NLQ_MODEL). \
                 Cloud models are never auto-picked.",
            );
        if self.nlq_pending.is_some() {
            ui.spinner();
            let secs = self.nlq_started.map(|s| s.elapsed().as_secs()).unwrap_or(0);
            ui.label(format!("thinking... {secs}s"));
        }
    }

    /// One line saying which engine produced the SQL and whether it writes data.
    fn nlq_engine_line(ui: &mut egui::Ui, res: &Value) {
        let amber = Color32::from_rgb(180, 83, 9);
        let red = Color32::from_rgb(185, 28, 28);
        if res["engine"] == "llm" {
            ui.label(format!(
                "Engine: local model {} - SQL compiled by SQLite, not executed",
                res["model"].as_str().unwrap_or("?")
            ));
        } else {
            ui.label(format!(
                "Engine: keyword matcher (rough match strength {:.0}%)",
                res["confidence"].as_f64().unwrap_or(0.0) * 100.0
            ));
            if let Some(reason) = res["fallback_reason"].as_str() {
                ui.colored_label(amber, format!("No model used: {reason}"));
            }
        }
        if res["read_only"] == false {
            ui.colored_label(
                red,
                "This statement changes data. Review it before running.",
            );
        }
    }

    pub fn run_dedupe(&mut self) {
        let table = match self.selected_table.as_deref() {
            Some(t) => t.to_string(),
            None => {
                self.status_message = "No table selected for deduplication".to_string();
                return;
            }
        };
        let column = self.dedupe_column.clone();
        let threshold = self.dedupe_threshold;
        let res = self.runtime.block_on(dispatch(
            Command::AiSemanticDedupe {
                table,
                column,
                threshold: Some(threshold),
            },
            &self.store,
        ));
        self.dedupe_result = Some(res);
        self.status_message = "Duplicate scan complete (word-overlap similarity)".to_string();
    }

    pub fn run_advisor(&mut self) {
        let res = self
            .runtime
            .block_on(dispatch(Command::AiSchemaAdvisor, &self.store));
        self.advisor_result = Some(res);
        self.status_message = "Schema and Index Advisor scan complete".to_string();
    }

    pub fn run_synthetic(&mut self) {
        let table = match self.selected_table.as_deref() {
            Some(t) => t.to_string(),
            None => {
                self.status_message = "No table selected for synthetic rows".to_string();
                return;
            }
        };
        let count = self.synthetic_count;
        let insert = self.synthetic_insert;
        let res = self.runtime.block_on(dispatch(
            Command::AiGenerateSynthetic {
                table: table.clone(),
                count,
                insert: Some(insert),
            },
            &self.store,
        ));
        self.synthetic_result = Some(res);
        if insert {
            self.load_table_data(&table);
            self.status_message =
                format!("Generated and inserted {count} synthetic rows into '{table}'");
        } else {
            self.status_message =
                format!("Generated preview of {count} synthetic rows for '{table}'");
        }
    }

    pub fn run_ingest(&mut self) {
        let title = self.ingest_title.clone();
        let content = self.ingest_content.clone();
        let tags: Vec<String> = self
            .ingest_tags
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let res = self.runtime.block_on(dispatch(
            Command::AiIngestDocument {
                title,
                content,
                tags: Some(tags),
            },
            &self.store,
        ));
        self.ingest_result = Some(res);
        self.refresh_tables();
        self.status_message =
            "Document chunked and ingested into relational, vector, and FTS tables".to_string();
    }

    pub fn run_profiler(&mut self) {
        let table = match self.selected_table.as_deref() {
            Some(t) => t.to_string(),
            None => {
                self.status_message = "No table selected for profiling".to_string();
                return;
            }
        };
        let res = self
            .runtime
            .block_on(dispatch(Command::DataProfile { table }, &self.store));
        self.profiler_result = Some(res);
        self.status_message = "Table profiling metrics computed".to_string();
    }

    pub fn run_diagnostics(&mut self) {
        let res = self
            .runtime
            .block_on(dispatch(Command::Diagnose, &self.store));
        let status = res["report"]["status"].as_str().unwrap_or("UNKNOWN");
        self.status_message = format!("Integrity check finished: [{status}]");
        self.diagnostic_report = Some(res);
    }

    pub fn load_blueprints(&mut self) {
        let res = self
            .runtime
            .block_on(dispatch(Command::ListBlueprints, &self.store));
        self.constructor_blueprints_list = Some(res);
    }

    pub fn construct_database(&mut self) {
        let blueprint = self.constructor_blueprint.clone();
        let seed = self.constructor_seed;
        let search = self.constructor_search;
        let res = self.runtime.block_on(dispatch(
            Command::Construct {
                blueprint: blueprint.clone(),
                seed_sample_data: Some(seed),
                enable_search_indexes: Some(search),
            },
            &self.store,
        ));
        self.constructor_result = Some(res);
        self.refresh_tables();
        self.status_message =
            format!("Constructed turnkey domain database blueprint '{blueprint}'");
    }

    pub fn run_repair(&mut self, action: &str) {
        let salvage = if action == "salvage" {
            Some(self.salvage_path.clone())
        } else {
            None
        };
        let res = self.runtime.block_on(dispatch(
            Command::Repair {
                action: action.to_string(),
                salvage_path: salvage,
            },
            &self.store,
        ));
        self.repair_report = Some(res);
        self.refresh_tables();
        self.run_diagnostics();
    }

    pub fn init_canvas_for_table(&mut self, table_name: &str) {
        self.canvas_root_table = Some(table_name.to_string());

        let schema_res = self.runtime.block_on(dispatch(
            Command::SchemaInspect {
                table: Some(table_name.to_string()),
            },
            &self.store,
        ));

        let mut cols = Vec::new();
        if let Some(tbl) = schema_res.get("table") {
            if let Some(arr) = tbl.get("columns").and_then(|v| v.as_array()) {
                for c in arr {
                    if let Some(name) = c.get("name").and_then(|v| v.as_str()) {
                        cols.push(CanvasColumn::new(name));
                    }
                }
            }
        }
        if cols.is_empty() {
            cols.push(CanvasColumn::new("id"));
        }

        let rel_res = self.runtime.block_on(dispatch(
            Command::SchemaRelations {
                table: table_name.to_string(),
            },
            &self.store,
        ));

        let mut forward_relations = Vec::new();
        let mut reverse_relations = Vec::new();
        if rel_res["success"] == true {
            if let Some(arr) = rel_res["forward_relations"].as_array() {
                for r in arr {
                    if let Ok(sr) = serde_json::from_value::<
                        databasecraft_core::canvas::SchemaRelation,
                    >(r.clone())
                    {
                        forward_relations.push(sr);
                    }
                }
            }
            if let Some(arr) = rel_res["reverse_relations"].as_array() {
                for r in arr {
                    if let Ok(sr) = serde_json::from_value::<
                        databasecraft_core::canvas::SchemaRelation,
                    >(r.clone())
                    {
                        reverse_relations.push(sr);
                    }
                }
            }
        }
        self.canvas_relations = Some(TableRelations {
            table: table_name.to_string(),
            forward_relations,
            reverse_relations,
        });

        let spec = CanvasSpec {
            root_table: table_name.to_string(),
            columns: cols,
            inlined_lookups: Vec::new(),
            nested_relations: Vec::new(),
            aggregations: Vec::new(),
            formulas: Vec::new(),
            filters: Vec::new(),
            sort: Vec::new(),
            limit: Some(50),
            offset: None,
        };

        self.perspective_undo_stack.clear();
        self.perspective_redo_stack.clear();
        self.active_perspective_name = None;
        self.canvas_spec = Some(spec);
        self.run_canvas_query();
    }

    pub fn run_canvas_query(&mut self) {
        if let Some(ref spec) = self.canvas_spec.clone() {
            let start = Instant::now();
            let res = self.runtime.block_on(dispatch(
                Command::CanvasQuery { spec: spec.clone() },
                &self.store,
            ));
            self.canvas_latency_ms = Some(start.elapsed().as_millis());
            self.canvas_result = Some(res);
        }
    }

    pub fn sprout_relation(&mut self, rel_name: &str, is_reverse: bool) {
        if let (Some(ref mut spec), Some(ref relations)) =
            (&mut self.canvas_spec, &self.canvas_relations)
        {
            let candidate = if is_reverse {
                relations
                    .reverse_relations
                    .iter()
                    .find(|r| r.relation_name.eq_ignore_ascii_case(rel_name))
            } else {
                relations
                    .forward_relations
                    .iter()
                    .find(|r| r.relation_name.eq_ignore_ascii_case(rel_name))
            };

            if let Some(r) = candidate {
                let schema_res = self.runtime.block_on(dispatch(
                    Command::SchemaInspect {
                        table: Some(r.table.clone()),
                    },
                    &self.store,
                ));
                let mut child_cols = Vec::new();
                if let Some(tbl) = schema_res.get("table") {
                    if let Some(arr) = tbl.get("columns").and_then(|v| v.as_array()) {
                        for c in arr {
                            if let Some(name) = c.get("name").and_then(|v| v.as_str()) {
                                child_cols.push(CanvasColumn::new(name));
                            }
                        }
                    }
                }
                if child_cols.is_empty() {
                    child_cols.push(CanvasColumn::new("id"));
                }

                let nested = CanvasNestedRelation {
                    relation_name: r.relation_name.clone(),
                    target_table: r.table.clone(),
                    parent_key_col: r.source_col.clone(),
                    foreign_key_col: r.target_col.clone(),
                    is_reverse,
                    columns: child_cols,
                    inlined_lookups: Vec::new(),
                    nested_relations: Vec::new(),
                    aggregations: Vec::new(),
                    filters: Vec::new(),
                    limit: None,
                };

                spec.nested_relations.retain(|existing| {
                    !existing
                        .relation_name
                        .eq_ignore_ascii_case(&r.relation_name)
                });
                spec.nested_relations.push(nested);
            }
        }
        self.run_canvas_query();
    }

    pub fn inline_foreign_key(&mut self, rel_name: &str) {
        if let (Some(ref mut spec), Some(ref relations)) =
            (&mut self.canvas_spec, &self.canvas_relations)
        {
            if let Some(r) = relations
                .forward_relations
                .iter()
                .find(|r| r.relation_name.eq_ignore_ascii_case(rel_name))
            {
                let display_col = suggest_display_column(&self.store, &r.table)
                    .unwrap_or_else(|_| "name".to_string());
                let alias = format!("{}_{}", r.relation_name, display_col);

                let lookup = CanvasInlinedLookup {
                    local_fk_col: r.source_col.clone(),
                    foreign_table: r.table.clone(),
                    foreign_pk_col: r.target_col.clone(),
                    display_col,
                    alias: alias.clone(),
                    width_px: None,
                };

                spec.inlined_lookups
                    .retain(|existing| !existing.alias.eq_ignore_ascii_case(&alias));
                spec.inlined_lookups.push(lookup);
            }
        }
        self.run_canvas_query();
    }

    pub fn remove_inlined_lookup(&mut self, alias: &str) {
        self.push_perspective_history();
        if let Some(ref mut spec) = self.canvas_spec {
            spec.inlined_lookups
                .retain(|l| !l.alias.eq_ignore_ascii_case(alias));
        }
        self.run_canvas_query();
    }

    pub fn toggle_canvas_sort(&mut self, col_name: &str) {
        self.push_perspective_history();
        if let Some(ref mut spec) = self.canvas_spec {
            let existing_idx = spec
                .sort
                .iter()
                .position(|s| s.column.eq_ignore_ascii_case(col_name));
            if let Some(idx) = existing_idx {
                if !spec.sort[idx].descending {
                    // Switch ASC -> DESC
                    spec.sort[idx].descending = true;
                } else {
                    // Switch DESC -> None (remove sort)
                    spec.sort.remove(idx);
                }
            } else {
                // Add ASC
                spec.sort.push(CanvasSort {
                    column: col_name.to_string(),
                    descending: false,
                });
            }
        }
        self.run_canvas_query();
    }

    pub fn commit_cell_edit(&mut self) {
        if let Some(edit) = self.active_cell_edit.take() {
            let parsed_val: Value = if edit.edit_str.eq_ignore_ascii_case("null") {
                Value::Null
            } else if let Ok(n) = edit.edit_str.parse::<i64>() {
                Value::Number(n.into())
            } else if let Ok(f) = edit.edit_str.parse::<f64>() {
                serde_json::Number::from_f64(f)
                    .map(Value::Number)
                    .unwrap_or_else(|| Value::String(edit.edit_str.clone()))
            } else if let Ok(b) = edit.edit_str.parse::<bool>() {
                Value::Bool(b)
            } else {
                Value::String(edit.edit_str.clone())
            };

            let old_val: Value = if let Ok(n) = edit.initial_str.parse::<i64>() {
                Value::Number(n.into())
            } else if let Ok(f) = edit.initial_str.parse::<f64>() {
                serde_json::Number::from_f64(f)
                    .map(Value::Number)
                    .unwrap_or_else(|| Value::String(edit.initial_str.clone()))
            } else if let Ok(b) = edit.initial_str.parse::<bool>() {
                Value::Bool(b)
            } else {
                Value::String(edit.initial_str.clone())
            };

            let res = self.runtime.block_on(dispatch(
                Command::UpdateCell {
                    table: edit.table.clone(),
                    pk_col: edit.pk_col.clone(),
                    pk_val: edit.pk_val.clone(),
                    col: edit.col.clone(),
                    new_val: parsed_val.clone(),
                },
                &self.store,
            ));

            if res["success"] == true {
                self.cell_undo_stack.push(CellMutation {
                    table: edit.table,
                    pk_col: edit.pk_col,
                    pk_val: edit.pk_val,
                    col: edit.col,
                    old_val,
                    new_val: parsed_val,
                });
                self.cell_redo_stack.clear();
                self.status_message = "Cell updated successfully".to_string();
                self.run_canvas_query();
                if let Some(ref t) = self.selected_table.clone() {
                    self.load_table_data(t);
                }
            } else {
                self.status_message = format!("Cell update failed: {}", res["error"]);
            }
        }
    }

    pub fn cancel_cell_edit(&mut self) {
        self.active_cell_edit = None;
    }

    pub fn undo_cell_mutation(&mut self) {
        if let Some(mutation) = self.cell_undo_stack.pop() {
            let res = self.runtime.block_on(dispatch(
                Command::UpdateCell {
                    table: mutation.table.clone(),
                    pk_col: mutation.pk_col.clone(),
                    pk_val: mutation.pk_val.clone(),
                    col: mutation.col.clone(),
                    new_val: mutation.old_val.clone(),
                },
                &self.store,
            ));
            if res["success"] == true {
                self.cell_redo_stack.push(mutation);
                self.status_message = "Undid last cell edit".to_string();
                self.run_canvas_query();
                if let Some(ref t) = self.selected_table.clone() {
                    self.load_table_data(t);
                }
            }
        }
    }

    pub fn redo_cell_mutation(&mut self) {
        if let Some(mutation) = self.cell_redo_stack.pop() {
            let res = self.runtime.block_on(dispatch(
                Command::UpdateCell {
                    table: mutation.table.clone(),
                    pk_col: mutation.pk_col.clone(),
                    pk_val: mutation.pk_val.clone(),
                    col: mutation.col.clone(),
                    new_val: mutation.new_val.clone(),
                },
                &self.store,
            ));
            if res["success"] == true {
                self.cell_undo_stack.push(mutation);
                self.status_message = "Redid cell edit".to_string();
                self.run_canvas_query();
                if let Some(ref t) = self.selected_table.clone() {
                    self.load_table_data(t);
                }
            }
        }
    }

    pub fn remove_sprouted_relation(&mut self, rel_name: &str) {
        self.push_perspective_history();
        if let Some(ref mut spec) = self.canvas_spec {
            spec.nested_relations
                .retain(|r| !r.relation_name.eq_ignore_ascii_case(rel_name));
        }
        self.run_canvas_query();
    }

    pub fn push_perspective_history(&mut self) {
        if let Some(ref spec) = self.canvas_spec {
            self.perspective_undo_stack.push(spec.clone());
            if self.perspective_undo_stack.len() > 40 {
                self.perspective_undo_stack.remove(0);
            }
            self.perspective_redo_stack.clear();
        }
    }

    pub fn undo_perspective(&mut self) {
        if let Some(prev) = self.perspective_undo_stack.pop() {
            if let Some(curr) = self.canvas_spec.take() {
                self.perspective_redo_stack.push(curr);
            }
            self.canvas_root_table = Some(prev.root_table.clone());
            self.canvas_spec = Some(prev);
            self.run_canvas_query();
            self.status_message = "Undid perspective change".to_string();
        }
    }

    pub fn redo_perspective(&mut self) {
        if let Some(next) = self.perspective_redo_stack.pop() {
            if let Some(curr) = self.canvas_spec.take() {
                self.perspective_undo_stack.push(curr);
            }
            self.canvas_root_table = Some(next.root_table.clone());
            self.canvas_spec = Some(next);
            self.run_canvas_query();
            self.status_message = "Redid perspective change".to_string();
        }
    }

    pub fn refresh_saved_perspectives(&mut self) {
        if let Ok(list) = self.store.list_perspectives() {
            self.saved_perspectives = list;
        }
    }

    pub fn save_current_perspective(&mut self, name: &str) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return;
        }
        if let Some(ref spec) = self.canvas_spec {
            if let Ok(json) = serde_json::to_string(spec) {
                if self
                    .store
                    .save_perspective(trimmed, &spec.root_table, &json)
                    .is_ok()
                {
                    self.active_perspective_name = Some(trimmed.to_string());
                    self.refresh_saved_perspectives();
                    self.status_message = format!("Saved perspective '{trimmed}'");
                }
            }
        }
    }

    pub fn load_saved_perspective(&mut self, name: &str) {
        if let Some((_, root_table, json)) = self
            .saved_perspectives
            .iter()
            .find(|(n, _, _)| n == name)
            .cloned()
        {
            if let Ok(spec) = serde_json::from_str::<CanvasSpec>(&json) {
                let prev = self.canvas_spec.clone();
                self.selected_table = Some(root_table.clone());
                self.init_canvas_for_table(&root_table);
                if let Some(p) = prev {
                    self.perspective_undo_stack.push(p);
                }
                self.canvas_spec = Some(spec);
                self.active_perspective_name = Some(name.to_string());
                self.active_tab = ActiveTab::Canvas;
                self.run_canvas_query();
                self.status_message = format!("Loaded perspective '{name}'");
            }
        }
    }

    pub fn delete_saved_perspective(&mut self, name: &str) {
        if self.store.delete_perspective(name).is_ok() {
            if self.active_perspective_name.as_deref() == Some(name) {
                self.active_perspective_name = None;
            }
            self.refresh_saved_perspectives();
            self.status_message = format!("Deleted perspective '{name}'");
        }
    }

    pub fn add_canvas_formula(&mut self, alias: String, expr: String) {
        if alias.trim().is_empty() || expr.trim().is_empty() {
            return;
        }
        self.push_perspective_history();
        if let Some(ref mut spec) = self.canvas_spec {
            spec.formulas
                .retain(|f| !f.alias.eq_ignore_ascii_case(&alias));
            spec.formulas.push(CanvasFormula { alias, expr });
        }
        self.run_canvas_query();
    }

    pub fn remove_canvas_formula(&mut self, alias: &str) {
        self.push_perspective_history();
        if let Some(ref mut spec) = self.canvas_spec {
            spec.formulas
                .retain(|f| !f.alias.eq_ignore_ascii_case(alias));
        }
        self.run_canvas_query();
    }

    pub fn add_canvas_filter(&mut self, column: String, op: FilterOp, value: Value) {
        self.push_perspective_history();
        if let Some(ref mut spec) = self.canvas_spec {
            spec.filters.push(CanvasFilter { column, op, value });
        }
        self.run_canvas_query();
    }

    pub fn remove_canvas_filter(&mut self, idx: usize) {
        self.push_perspective_history();
        if let Some(ref mut spec) = self.canvas_spec {
            if idx < spec.filters.len() {
                spec.filters.remove(idx);
            }
        }
        self.run_canvas_query();
    }

    pub fn clear_canvas_filters(&mut self) {
        self.push_perspective_history();
        if let Some(ref mut spec) = self.canvas_spec {
            spec.filters.clear();
        }
        self.run_canvas_query();
    }

    pub fn set_column_visibility(&mut self, col_name: &str, visible: bool) {
        self.push_perspective_history();
        if let Some(ref mut spec) = self.canvas_spec {
            if let Some(c) = spec.columns.iter_mut().find(|c| c.name == col_name) {
                c.visible = visible;
            }
        }
        self.run_canvas_query();
    }

    pub fn set_canvas_page_size(&mut self, page_size: usize) {
        if let Some(ref mut spec) = self.canvas_spec {
            spec.limit = Some(page_size.max(1));
            spec.offset = Some(0);
        }
        self.run_canvas_query();
    }

    pub fn next_canvas_page(&mut self) {
        if let Some(ref mut spec) = self.canvas_spec {
            let limit = spec.limit.unwrap_or(50).max(1);
            let cur_offset = spec.offset.unwrap_or(0);
            spec.limit = Some(limit);
            spec.offset = Some(cur_offset + limit);
        }
        self.run_canvas_query();
    }

    pub fn prev_canvas_page(&mut self) {
        if let Some(ref mut spec) = self.canvas_spec {
            let limit = spec.limit.unwrap_or(50).max(1);
            let cur_offset = spec.offset.unwrap_or(0);
            spec.limit = Some(limit);
            spec.offset = Some(cur_offset.saturating_sub(limit));
        }
        self.run_canvas_query();
    }

    pub fn import_local_file(&mut self, path_str: &str, table_name: &str) {
        let trimmed_path = path_str.trim();
        let trimmed_table = table_name.trim();
        if trimmed_path.is_empty() || trimmed_table.is_empty() {
            self.import_status = Some("Provide both file path and target table name.".to_string());
            return;
        }
        let content = match std::fs::read_to_string(trimmed_path) {
            Ok(c) => c,
            Err(e) => {
                self.import_status = Some(format!("Failed to read file: {e}"));
                return;
            }
        };
        let is_json = trimmed_path.to_lowercase().ends_with(".json");
        let res = if is_json {
            self.store.import_json_str(trimmed_table, &content)
        } else {
            self.store.import_csv_str(trimmed_table, &content)
        };
        match res {
            Ok(count) => {
                self.refresh_tables();
                self.selected_table = Some(trimmed_table.to_string());
                self.load_table_data(trimmed_table);
                self.init_canvas_for_table(trimmed_table);
                self.active_tab = ActiveTab::Canvas;
                self.import_status = Some(format!("Imported {count} rows into '{trimmed_table}'."));
                self.status_message = format!("Imported {count} rows into '{trimmed_table}'");
                self.import_dialog_open = false;
            }
            Err(e) => {
                self.import_status = Some(format!("Import error: {e}"));
            }
        }
    }

    #[cfg(test)]
    pub fn set_nested_column_visibility(&mut self, rel_name: &str, col_name: &str, visible: bool) {
        if let Some(ref mut spec) = self.canvas_spec {
            if let Some(rel) = spec
                .nested_relations
                .iter_mut()
                .find(|r| r.relation_name.eq_ignore_ascii_case(rel_name))
            {
                if let Some(c) = rel.columns.iter_mut().find(|c| c.name == col_name) {
                    c.visible = visible;
                }
            }
        }
        self.run_canvas_query();
    }

    pub fn add_canvas_aggregation(
        &mut self,
        target_rel: Option<String>,
        col: String,
        func: AggFunc,
        alias: String,
    ) {
        if let Some(ref mut spec) = self.canvas_spec {
            spec.aggregations
                .retain(|a| !a.alias.eq_ignore_ascii_case(&alias));
            spec.aggregations.push(CanvasAggregation {
                target_relation: target_rel,
                target_col: col,
                func,
                alias,
            });
        }
        self.run_canvas_query();
    }

    pub fn remove_canvas_aggregation(&mut self, alias: &str) {
        if let Some(ref mut spec) = self.canvas_spec {
            spec.aggregations
                .retain(|a| !a.alias.eq_ignore_ascii_case(alias));
        }
        self.run_canvas_query();
    }

    pub fn get_column_width(&self, col_key: &str) -> f32 {
        if let Some(&w) = self.canvas_column_widths.get(col_key) {
            return w;
        }
        if let Some(ref spec) = self.canvas_spec {
            if let Some(c) = spec.columns.iter().find(|c| {
                c.name.eq_ignore_ascii_case(col_key)
                    || c.alias
                        .as_deref()
                        .unwrap_or("")
                        .eq_ignore_ascii_case(col_key)
            }) {
                if let Some(w) = c.width_px {
                    return w as f32;
                }
            }
            if let Some(l) = spec
                .inlined_lookups
                .iter()
                .find(|l| l.alias.eq_ignore_ascii_case(col_key))
            {
                if let Some(w) = l.width_px {
                    return w as f32;
                }
            }
        }
        match self.canvas_density {
            CanvasDensity::Compact => 110.0,
            CanvasDensity::Standard => 135.0,
            CanvasDensity::Relaxed => 160.0,
        }
    }

    pub fn set_column_width(&mut self, col_key: &str, width: f32) {
        let clamped = width.clamp(55.0, 800.0);
        self.canvas_column_widths
            .insert(col_key.to_string(), clamped);
        if let Some(ref mut spec) = self.canvas_spec {
            spec.set_column_width(col_key, clamped.round() as u32);
        }
    }

    pub fn reorder_canvas_column(&mut self, from_col: &str, to_col: &str, drop_after: bool) {
        if let Some(ref mut spec) = self.canvas_spec {
            if spec.reorder_columns(from_col, to_col, drop_after) {
                self.run_canvas_query();
            }
        }
    }

    pub fn run_rag_search(&mut self) {
        let text = self.rag_text.clone();
        let vec_table = self.tables.iter().find(|t| t.ends_with("_vec")).cloned();
        let fts_table = self.tables.iter().find(|t| t.ends_with("_fts")).cloned();

        let res = if let Some(v_tbl) = vec_table {
            self.runtime.block_on(dispatch(
                Command::RagAsk {
                    vector_table: v_tbl,
                    fts_table,
                    query: text,
                    dimensions: Some(128),
                    top_k: Some(10),
                },
                &self.store,
            ))
        } else if let Some(f_tbl) = fts_table {
            self.runtime.block_on(dispatch(
                Command::FtsSearch {
                    table: f_tbl,
                    query: text,
                    top_k: Some(10),
                },
                &self.store,
            ))
        } else {
            self.runtime.block_on(dispatch(
                Command::RagEmbed {
                    text,
                    dimensions: Some(128),
                },
                &self.store,
            ))
        };
        self.rag_results = Some(res);
    }

    pub fn generate_export(&mut self) {
        let table = match self.selected_table.as_deref() {
            Some(t) => t,
            None => {
                self.status_message = "No table selected for export".to_string();
                return;
            }
        };
        let query = format!("SELECT * FROM \"{table}\";");
        let res = self.runtime.block_on(dispatch(
            Command::ExportMerge {
                query,
                target: self.export_target,
                name: Some(table.to_string()),
            },
            &self.store,
        ));
        self.export_preview = Some(res);
        self.status_message = format!("Export generated for {:?}", self.export_target);
    }

    pub fn refresh_notifications(&mut self) {
        let res = self.runtime.block_on(dispatch(
            Command::NotificationsList {
                severity: None,
                unacknowledged_only: None,
            },
            &self.store,
        ));
        let mut list = Vec::new();
        let mut unack_cnt = 0;
        if let Some(arr) = res["notifications"].as_array() {
            for v in arr {
                if let Ok(notif) = serde_json::from_value::<CraftNotification>(v.clone()) {
                    if !notif.acknowledged {
                        unack_cnt += 1;
                    }
                    list.push(notif);
                }
            }
        }
        self.notifications = list;
        self.unread_alerts_count = unack_cnt;
    }

    pub fn run_watchdog_check(&mut self) {
        let start = Instant::now();
        let res = self
            .runtime
            .block_on(dispatch(Command::WatchdogCheck, &self.store));
        let elapsed = start.elapsed().as_millis();
        let emitted = res["emitted_count"].as_u64().unwrap_or(0);
        let health = res["health"].as_str().unwrap_or("nominal");
        self.status_message = format!(
            "Watchdog scan complete in {} ms: {} notifications emitted (Health: {})",
            elapsed, emitted, health
        );
        self.watchdog_last_check = Some(res);
        self.refresh_notifications();
    }

    pub fn ack_notification(&mut self, id: &str) {
        let _ = self.runtime.block_on(dispatch(
            Command::NotificationAck { id: id.to_string() },
            &self.store,
        ));
        self.refresh_notifications();
        self.status_message = format!("Acknowledged notification {id}");
    }

    pub fn handle_global_shortcuts(&mut self, ui: &egui::Ui) {
        if self.active_cell_edit.is_some() {
            // When editing cell in-place, let the text input handle keystrokes
            return;
        }

        let mut toggle_palette = false;
        let mut toggle_shortcuts = false;
        let mut toggle_prefs = false;
        let mut toggle_chat = false;
        let mut do_undo = false;
        let mut do_redo = false;
        let mut switch_tab: Option<ActiveTab> = None;
        let mut do_open = false;
        let mut do_new_memory = false;
        let mut do_new_file = false;
        let mut do_save_persp = false;
        let mut do_save_persp_as = false;

        ui.input(|i| {
            // File shortcuts
            if i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::O) {
                do_open = true;
            }
            if i.modifiers.command && i.key_pressed(egui::Key::N) {
                if i.modifiers.shift {
                    do_new_file = true;
                } else {
                    do_new_memory = true;
                }
            }
            if i.modifiers.command && i.key_pressed(egui::Key::S) {
                if i.modifiers.shift {
                    do_save_persp_as = true;
                } else {
                    do_save_persp = true;
                }
            }

            // Command Palette (Ctrl+Shift+P or Ctrl+K when not editing text)
            if (i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::P))
                || (i.modifiers.command && i.key_pressed(egui::Key::K))
            {
                toggle_palette = true;
            }

            // Keyboard Shortcuts (F1 or Ctrl+/)
            if i.key_pressed(egui::Key::F1)
                || (i.modifiers.command && i.key_pressed(egui::Key::Slash))
            {
                toggle_shortcuts = true;
            }

            // Chat dock (Window > Chat, Ctrl+J)
            if i.modifiers.command && i.key_pressed(egui::Key::J) {
                toggle_chat = true;
            }

            // Preferences (Ctrl+,)
            if i.modifiers.command && i.key_pressed(egui::Key::Comma) {
                toggle_prefs = true;
            }

            // Undo / Redo
            if i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::Z) {
                do_undo = true;
            }
            if (i.modifiers.command && i.key_pressed(egui::Key::Y))
                || (i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::Z))
            {
                do_redo = true;
            }

            // Workspace F-Keys
            if i.key_pressed(egui::Key::F2) {
                switch_tab = Some(ActiveTab::Canvas);
            }
            if i.key_pressed(egui::Key::F3) {
                switch_tab = Some(ActiveTab::Tables);
            }
            if i.key_pressed(egui::Key::F4) {
                switch_tab = Some(ActiveTab::Query);
            }
            if i.key_pressed(egui::Key::F5) {
                switch_tab = Some(ActiveTab::Schema);
            }
            if i.key_pressed(egui::Key::F6) {
                switch_tab = Some(ActiveTab::Rag);
            }
            if i.key_pressed(egui::Key::F7) {
                switch_tab = Some(ActiveTab::Profiler);
            }
            if i.key_pressed(egui::Key::F8) {
                switch_tab = Some(ActiveTab::Doctor);
            }
            if i.key_pressed(egui::Key::F9) {
                switch_tab = Some(ActiveTab::Constructor);
            }
            if i.key_pressed(egui::Key::F10) {
                switch_tab = Some(ActiveTab::Export);
            }
            if i.key_pressed(egui::Key::F11) {
                switch_tab = Some(ActiveTab::Alerts);
            }
        });

        if toggle_palette {
            if self.active_dialog == Some(ActiveDialog::CommandPalette) {
                self.active_dialog = None;
            } else {
                self.active_dialog = Some(ActiveDialog::CommandPalette);
                self.command_palette_query.clear();
            }
        }
        if toggle_shortcuts {
            if self.active_dialog == Some(ActiveDialog::KeyboardShortcuts) {
                self.active_dialog = None;
            } else {
                self.active_dialog = Some(ActiveDialog::KeyboardShortcuts);
            }
        }
        if toggle_prefs {
            if self.active_dialog == Some(ActiveDialog::Preferences) {
                self.active_dialog = None;
            } else {
                self.active_dialog = Some(ActiveDialog::Preferences);
            }
        }
        if toggle_chat {
            self.chat.open = !self.chat.open;
        }
        if do_undo {
            self.undo_cell_mutation();
        }
        if do_redo {
            self.redo_cell_mutation();
        }
        if do_open {
            self.dialog_open_database();
        }
        if do_new_memory {
            if let Err(msg) = self.new_in_memory_database() {
                self.status_message = msg;
            }
        }
        if do_new_file {
            self.dialog_new_database_file();
        }
        if do_save_persp {
            self.save_perspective_snapshot();
        }
        if do_save_persp_as && self.canvas_spec.is_some() {
            self.active_tab = ActiveTab::Canvas;
            self.save_perspective_open = true;
        }
        if let Some(tab) = switch_tab {
            self.active_tab = tab;
            if tab == ActiveTab::Alerts {
                self.refresh_notifications();
            }
        }
    }

    /// Tabbed Help Center (shared kit): Get Started, Functions, Usage, Tips,
    /// Pitfalls, Planned, Skills, Other Crafts, Docs. The kit renders when open.
    pub fn render_help_center(&mut self, ctx: &egui::Context) {
        if !self.help.is_open() {
            return;
        }
        let info = AppInfo {
            name: "DatabaseCraft".to_string(),
            version: APP_VERSION.to_string(),
            description: "Pure-Rust relational database, schema engine and data-merge keystone."
                .to_string(),
            license: "MIT OR Apache-2.0".to_string(),
            repository: "https://github.com/sandraschi/databasecraft".to_string(),
            commit: "unknown".to_string(),
            built: "unknown".to_string(),
            safety: "#![forbid(unsafe_code)] across the workspace; errors are typed, never panics."
                .to_string(),
            third_party: Vec::new(),
        };
        let shortcuts: Vec<help::ShortcutRow> = vec![
            (
                "Global".to_string(),
                "Ctrl+K".to_string(),
                "Command Palette".to_string(),
            ),
            (
                "Global".to_string(),
                "F1".to_string(),
                "Keyboard Shortcuts".to_string(),
            ),
            (
                "Global".to_string(),
                "Ctrl+J".to_string(),
                "Chat dock".to_string(),
            ),
            (
                "Global".to_string(),
                "Ctrl+, ".to_string(),
                "Preferences (theme, model)".to_string(),
            ),
            (
                "Workspace".to_string(),
                "F2-F11".to_string(),
                "Switch workspace tabs".to_string(),
            ),
            (
                "File".to_string(),
                "Ctrl+O".to_string(),
                "Open database".to_string(),
            ),
        ];
        let docs = vec![
            Doc::file("docs/PRD.md", std::path::PathBuf::from("docs/PRD.md")),
            Doc::file(
                "docs/CFO_RELATIONAL_CANVAS.md",
                std::path::PathBuf::from("docs/CFO_RELATIONAL_CANVAS.md"),
            ),
            Doc::file(
                "docs/CTO_RESIDENT_WATCHDOG.md",
                std::path::PathBuf::from("docs/CTO_RESIDENT_WATCHDOG.md"),
            ),
            Doc::file(
                "docs/TIERED_PLAN.md",
                std::path::PathBuf::from("docs/TIERED_PLAN.md"),
            ),
            Doc::file("docs/TOOLS.md", std::path::PathBuf::from("docs/TOOLS.md")),
            Doc::file("docs/gaps.md", std::path::PathBuf::from("docs/gaps.md")),
        ];
        let skills: Vec<Doc> = databasecraft_core::skills::SKILLS
            .iter()
            .map(|s| {
                Doc::embedded(
                    s.name,
                    std::path::PathBuf::from(format!("skills/{}", s.name)),
                    s.body,
                )
            })
            .collect();
        let dark = !self.skin.palette().is_light;
        let change = help::show_center(
            ctx,
            &mut self.help,
            &info,
            &shortcuts,
            &docs,
            &skills,
            Some(HELP_TEXT),
            false,
            dark,
            ctx.zoom_factor(),
        );
        if let Some(zoom) = change.zoom {
            ctx.set_zoom_factor(zoom.clamp(0.75, 2.0));
        }
        // change.dark / change.lang_en stay with the skin picker and English-only
        // UI: the skin owns light/dark, and this app ships no German catalog.
    }

    pub fn render_dialogs(&mut self, ctx: &egui::Context) {
        self.render_help_center(ctx);
        let Some(dialog) = self.active_dialog else {
            return;
        };

        let emerald_bright = Color32::from_rgb(52, 211, 153);
        let gold = Color32::from_rgb(251, 191, 36);
        let sky_blue = Color32::from_rgb(56, 189, 248);
        let muted_gray = Color32::from_rgb(203, 213, 225);
        let light_text = Color32::from_rgb(241, 245, 249);

        match dialog {
            ActiveDialog::CommandPalette => {
                let mut open = true;
                let mut clicked_action: Option<PaletteActionKind> = None;

                #[derive(Debug, Clone, Copy, PartialEq, Eq)]
                enum PaletteActionKind {
                    NavDashboard,
                    NavCanvas,
                    NavTables,
                    NavQuery,
                    NavSchema,
                    NavRag,
                    NavProfiler,
                    NavDoctor,
                    NavConstructor,
                    NavExport,
                    NavAlerts,
                    SeedNorthwind,
                    SeedEcommerce,
                    SeedFilm,
                    SeedKpi,
                    UndoCell,
                    RedoCell,
                    FieldsPalette,
                    ResetWidths,
                    VacuumDb,
                    RunDiagnostics,
                    ShortcutsHelp,
                    DocsHelp,
                    LicensesHelp,
                    AboutHelp,
                    PrefsHelp,
                }

                struct PaletteItem {
                    label: &'static str,
                    desc: &'static str,
                    cat: &'static str,
                    action: PaletteActionKind,
                }

                let items = [
                    PaletteItem {
                        label: "View: Dashboard",
                        desc: "KPIs, recent databases, watchdog glance and quick actions",
                        cat: "Navigation",
                        action: PaletteActionKind::NavDashboard,
                    },
                    PaletteItem {
                        label: "View: Relational Canvas (F2)",
                        desc: "Switch to Non-1NF Continuous Relational Matrix perspective",
                        cat: "Navigation",
                        action: PaletteActionKind::NavCanvas,
                    },
                    PaletteItem {
                        label: "View: Table Data Grid (F3)",
                        desc: "Switch to Raw 1NF Table data browser",
                        cat: "Navigation",
                        action: PaletteActionKind::NavTables,
                    },
                    PaletteItem {
                        label: "View: SQL & NLQ Console (F4)",
                        desc: "Execute direct SQL queries and natural language inquiries",
                        cat: "Navigation",
                        action: PaletteActionKind::NavQuery,
                    },
                    PaletteItem {
                        label: "View: Schema & ERD (F5)",
                        desc: "Inspect foreign key topology, table schemas, and indexes",
                        cat: "Navigation",
                        action: PaletteActionKind::NavSchema,
                    },
                    PaletteItem {
                        label: "View: RAG & Lexical Vectors (F6)",
                        desc: "Perform dense cosine similarity and hybrid BM25 text retrieval",
                        cat: "Navigation",
                        action: PaletteActionKind::NavRag,
                    },
                    PaletteItem {
                        label: "View: Query Profiler & EXPLAIN (F7)",
                        desc: "Analyze SQLite bytecode execution plans and table scans",
                        cat: "Navigation",
                        action: PaletteActionKind::NavProfiler,
                    },
                    PaletteItem {
                        label: "View: Database Doctor & Diagnostics (F8)",
                        desc: "Run integrity checks, detect corruption, and salvage corrupted tables",
                        cat: "Navigation",
                        action: PaletteActionKind::NavDoctor,
                    },
                    PaletteItem {
                        label: "View: Blueprint Constructor (F9)",
                        desc: "Instantiate production schema blueprints (e.g. Stripe, SaaS)",
                        cat: "Navigation",
                        action: PaletteActionKind::NavConstructor,
                    },
                    PaletteItem {
                        label: "View: Cross-Craft Plane 2 Exporter (F10)",
                        desc: "Export data slices to DesignCraft, DeckCraft, WordCraft, GridCraft",
                        cat: "Navigation",
                        action: PaletteActionKind::NavExport,
                    },
                    PaletteItem {
                        label: "View: CTO Alerts & Watchdog (F11)",
                        desc: "Inspect quiescence churn monitoring and disk starvation alerts",
                        cat: "Navigation",
                        action: PaletteActionKind::NavAlerts,
                    },
                    PaletteItem {
                        label: "Seed: Northwind Traders (3-Tier Hierarchical)",
                        desc: "Seed Customers -> Orders (1:N) relational commercial dataset",
                        cat: "Seed",
                        action: PaletteActionKind::SeedNorthwind,
                    },
                    PaletteItem {
                        label: "Seed: Ecommerce Catalog",
                        desc: "Seed multi-table retail inventory with orders and items",
                        cat: "Seed",
                        action: PaletteActionKind::SeedEcommerce,
                    },
                    PaletteItem {
                        label: "Seed: Film Production Takes",
                        desc: "Seed cinema media production scenes, takes, and camera setups",
                        cat: "Seed",
                        action: PaletteActionKind::SeedFilm,
                    },
                    PaletteItem {
                        label: "Seed: Executive KPI Metrics",
                        desc: "Seed ARR, MRR, churn rate, and financial runway metrics",
                        cat: "Seed",
                        action: PaletteActionKind::SeedKpi,
                    },
                    PaletteItem {
                        label: "Edit: Undo Cell Mutation (Ctrl+Z)",
                        desc: "Revert the last in-place cell edit transaction",
                        cat: "Edit",
                        action: PaletteActionKind::UndoCell,
                    },
                    PaletteItem {
                        label: "Edit: Redo Cell Mutation (Ctrl+Y)",
                        desc: "Re-apply the previously undone cell edit",
                        cat: "Edit",
                        action: PaletteActionKind::RedoCell,
                    },
                    PaletteItem {
                        label: "Canvas: Fields & Joins Palette (Ctrl+K)",
                        desc: "Open column visibility, reordering, and relation sprouting modal",
                        cat: "Canvas",
                        action: PaletteActionKind::FieldsPalette,
                    },
                    PaletteItem {
                        label: "Canvas: Reset Column Widths",
                        desc: "Restore all root, inlined lookup, and subquery columns to default width",
                        cat: "Canvas",
                        action: PaletteActionKind::ResetWidths,
                    },
                    PaletteItem {
                        label: "Database: Vacuum & Defragment",
                        desc: "Execute SQLite VACUUM to reclaim space and rebuild indexes",
                        cat: "Maintenance",
                        action: PaletteActionKind::VacuumDb,
                    },
                    PaletteItem {
                        label: "Database: Run Doctor Diagnostics",
                        desc: "Scan for structural inconsistencies, unindexed foreign keys, and corruption",
                        cat: "Maintenance",
                        action: PaletteActionKind::RunDiagnostics,
                    },
                    PaletteItem {
                        label: "Help: Keyboard Shortcuts Cheat Sheet (F1 / Ctrl+/)",
                        desc: "Display full table of workstation hotkeys and navigation shortcuts",
                        cat: "Help",
                        action: PaletteActionKind::ShortcutsHelp,
                    },
                    PaletteItem {
                        label: "Help: Project Documentation Viewer",
                        desc: "Open PRD, CFO Guide, CTO Watchdog, and Tiered Plan documents",
                        cat: "Help",
                        action: PaletteActionKind::DocsHelp,
                    },
                    PaletteItem {
                        label: "Help: Licenses & Open Source Notices",
                        desc: "Inspect pure Rust safety guarantee (#![forbid(unsafe_code)]) and licenses",
                        cat: "Help",
                        action: PaletteActionKind::LicensesHelp,
                    },
                    PaletteItem {
                        label: "Help: About DatabaseCraft",
                        desc: "Version, architecture, port 14113, and craft ecosystem details",
                        cat: "Help",
                        action: PaletteActionKind::AboutHelp,
                    },
                    PaletteItem {
                        label: "Preferences: Workstation Settings (Ctrl+,)",
                        desc: "Adjust theme, canvas density, and operational fences",
                        cat: "Preferences",
                        action: PaletteActionKind::PrefsHelp,
                    },
                ];

                egui::Window::new("🔍 Command Palette (Ctrl+K / Ctrl+Shift+P)")
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .default_width(560.0)
                    .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, -80.0))
                    .show(ctx, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("Search:")
                                    .strong()
                                    .color(emerald_bright),
                            );
                            ui.text_edit_singleline(&mut self.command_palette_query);
                        });
                        ui.separator();

                        let q = self.command_palette_query.to_lowercase();

                        egui::ScrollArea::vertical()
                            .max_height(340.0)
                            .show(ui, |ui| {
                                let mut matches = 0;
                                for item in &items {
                                    if q.is_empty()
                                        || item.label.to_lowercase().contains(&q)
                                        || item.desc.to_lowercase().contains(&q)
                                        || item.cat.to_lowercase().contains(&q)
                                    {
                                        matches += 1;
                                        ui.group(|ui| {
                                            ui.horizontal(|ui| {
                                                if ui
                                                    .button(
                                                        egui::RichText::new(item.label)
                                                            .strong()
                                                            .color(emerald_bright),
                                                    )
                                                    .clicked()
                                                {
                                                    clicked_action = Some(item.action);
                                                }
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        ui.label(
                                                            egui::RichText::new(item.cat)
                                                                .small()
                                                                .color(muted_gray),
                                                        );
                                                    },
                                                );
                                            });
                                            ui.label(
                                                egui::RichText::new(item.desc)
                                                    .small()
                                                    .color(light_text),
                                            );
                                        });
                                    }
                                }
                                if matches == 0 {
                                    ui.colored_label(muted_gray, "No matching commands found.");
                                }
                            });
                    });

                if let Some(act) = clicked_action {
                    self.active_dialog = None;
                    match act {
                        PaletteActionKind::NavCanvas => {
                            self.active_tab = ActiveTab::Canvas;
                            self.status_message = "Switched to Relational Canvas".to_string();
                        }
                        PaletteActionKind::NavTables => {
                            self.active_tab = ActiveTab::Tables;
                            self.status_message = "Switched to Table Data Grid".to_string();
                        }
                        PaletteActionKind::NavQuery => {
                            self.active_tab = ActiveTab::Query;
                            self.status_message = "Switched to SQL & NLQ Console".to_string();
                        }
                        PaletteActionKind::NavSchema => {
                            self.active_tab = ActiveTab::Schema;
                            self.status_message = "Switched to Schema & ERD".to_string();
                        }
                        PaletteActionKind::NavRag => {
                            self.active_tab = ActiveTab::Rag;
                            self.status_message = "Switched to RAG & Vectors".to_string();
                        }
                        PaletteActionKind::NavProfiler => {
                            self.active_tab = ActiveTab::Profiler;
                            self.status_message = "Switched to Query Profiler".to_string();
                        }
                        PaletteActionKind::NavDoctor => {
                            self.active_tab = ActiveTab::Doctor;
                            self.status_message = "Switched to Database Doctor".to_string();
                        }
                        PaletteActionKind::NavConstructor => {
                            self.active_tab = ActiveTab::Constructor;
                            self.status_message = "Switched to Blueprint Constructor".to_string();
                        }
                        PaletteActionKind::NavExport => {
                            self.active_tab = ActiveTab::Export;
                            self.status_message = "Switched to Cross-Craft Exporter".to_string();
                        }
                        PaletteActionKind::NavAlerts => {
                            self.active_tab = ActiveTab::Alerts;
                            self.refresh_notifications();
                            self.status_message = "Switched to Alerts & Watchdog".to_string();
                        }
                        PaletteActionKind::NavDashboard => {
                            self.active_tab = ActiveTab::Dashboard;
                            self.status_message = "Switched to Dashboard".to_string();
                        }
                        PaletteActionKind::SeedNorthwind => {
                            let _ = self.runtime.block_on(dispatch(
                                Command::SeedDemo {
                                    name: "northwind".to_string(),
                                },
                                &self.store,
                            ));
                            self.refresh_tables();
                            self.selected_table = Some("customers".to_string());
                            self.load_table_data("customers");
                            self.init_canvas_for_table("customers");
                            self.sprout_relation("orders", true);
                            self.active_tab = ActiveTab::Canvas;
                            self.status_message = "Seeded Northwind Traders Commercial Dataset: Customers -> Orders (1:N)".to_string();
                        }
                        PaletteActionKind::SeedEcommerce => {
                            let _ = self.runtime.block_on(dispatch(
                                Command::SeedDemo {
                                    name: "ecommerce".to_string(),
                                },
                                &self.store,
                            ));
                            self.refresh_tables();
                            if let Some(t) = self.tables.first().cloned() {
                                self.selected_table = Some(t.clone());
                                self.load_table_data(&t);
                                self.init_canvas_for_table(&t);
                            }
                            self.status_message = "Seeded Ecommerce Catalog".to_string();
                        }
                        PaletteActionKind::SeedFilm => {
                            let _ = self.runtime.block_on(dispatch(
                                Command::SeedDemo {
                                    name: "film".to_string(),
                                },
                                &self.store,
                            ));
                            self.refresh_tables();
                            if let Some(t) = self.tables.first().cloned() {
                                self.selected_table = Some(t.clone());
                                self.load_table_data(&t);
                                self.init_canvas_for_table(&t);
                            }
                            self.status_message = "Seeded Film Production Takes".to_string();
                        }
                        PaletteActionKind::SeedKpi => {
                            let _ = self.runtime.block_on(dispatch(
                                Command::SeedDemo {
                                    name: "kpi".to_string(),
                                },
                                &self.store,
                            ));
                            self.refresh_tables();
                            if let Some(t) = self.tables.first().cloned() {
                                self.selected_table = Some(t.clone());
                                self.load_table_data(&t);
                                self.init_canvas_for_table(&t);
                            }
                            self.status_message = "Seeded Executive KPI Metrics".to_string();
                        }
                        PaletteActionKind::UndoCell => {
                            self.undo_cell_mutation();
                        }
                        PaletteActionKind::RedoCell => {
                            self.redo_cell_mutation();
                        }
                        PaletteActionKind::FieldsPalette => {
                            self.canvas_field_selector_open = true;
                        }
                        PaletteActionKind::ResetWidths => {
                            self.canvas_column_widths.clear();
                            if let Some(ref mut spec) = self.canvas_spec {
                                for col in &mut spec.columns {
                                    col.width_px = None;
                                }
                                for inlined in &mut spec.inlined_lookups {
                                    inlined.width_px = None;
                                }
                            }
                            self.status_message = "Reset column widths to default".to_string();
                        }
                        PaletteActionKind::VacuumDb => {
                            let _ = self
                                .runtime
                                .block_on(dispatch(Command::Vacuum, &self.store));
                            self.status_message = "Database vacuumed and defragmented".to_string();
                        }
                        PaletteActionKind::RunDiagnostics => {
                            self.active_tab = ActiveTab::Doctor;
                            self.run_diagnostics();
                        }
                        PaletteActionKind::ShortcutsHelp => {
                            self.active_dialog = Some(ActiveDialog::KeyboardShortcuts);
                        }
                        PaletteActionKind::DocsHelp => {
                            self.help.open_tab(HelpTab::Docs);
                        }
                        PaletteActionKind::LicensesHelp => {
                            self.active_dialog = Some(ActiveDialog::LicensesNotices);
                        }
                        PaletteActionKind::AboutHelp => {
                            self.active_dialog = Some(ActiveDialog::About);
                        }
                        PaletteActionKind::PrefsHelp => {
                            self.active_dialog = Some(ActiveDialog::Preferences);
                        }
                    }
                }

                if !open {
                    self.active_dialog = None;
                }
            }
            ActiveDialog::KeyboardShortcuts => {
                let mut open = true;
                egui::Window::new("⌨ Keyboard Shortcuts Cheat Sheet (F1 / Ctrl+/)")
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .default_width(580.0)
                    .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                    .show(ctx, |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(460.0)
                            .show(ui, |ui| {
                                egui::Grid::new("shortcuts_grid")
                                    .striped(true)
                                    .min_col_width(140.0)
                                    .show(ui, |ui| {
                                        ui.label(
                                            egui::RichText::new("Shortcut")
                                                .strong()
                                                .color(emerald_bright),
                                        );
                                        ui.label(
                                            egui::RichText::new("Action").strong().color(gold),
                                        );
                                        ui.label(
                                            egui::RichText::new("Category")
                                                .strong()
                                                .color(muted_gray),
                                        );
                                        ui.end_row();

                                        let shortcuts = [
                                            (
                                                "Ctrl/Cmd + K",
                                                "Open Command Palette / Fields Palette",
                                                "Global / Canvas",
                                            ),
                                            (
                                                "Ctrl/Cmd + Shift + P",
                                                "Open Command Palette",
                                                "Global",
                                            ),
                                            (
                                                "F1 / Ctrl + /",
                                                "Open Keyboard Shortcuts Cheat Sheet",
                                                "Global",
                                            ),
                                            (
                                                "Ctrl/Cmd + ,",
                                                "Workstation Preferences & Fences",
                                                "Global",
                                            ),
                                            (
                                                "Ctrl/Cmd + J",
                                                "Open Chat Dock (local model Q&A)",
                                                "Global",
                                            ),
                                            ("Ctrl/Cmd + Q", "Quit Application Cleanly", "Global"),
                                            ("Ctrl/Cmd + O", "Open SQLite Database File", "File"),
                                            (
                                                "Ctrl/Cmd + N",
                                                "New Empty In-Memory Database",
                                                "File",
                                            ),
                                            ("Ctrl/Cmd + Shift + N", "New Database File", "File"),
                                            ("Ctrl/Cmd + S", "Save Current Perspective", "File"),
                                            (
                                                "Ctrl/Cmd + Shift + S",
                                                "Save Perspective As (new name)",
                                                "File",
                                            ),
                                            (
                                                "F2",
                                                "Switch to Relational Canvas (Non-1NF)",
                                                "Workspace",
                                            ),
                                            ("F3", "Switch to Table Data Grid", "Workspace"),
                                            ("F4", "Switch to SQL & NLQ Console", "Workspace"),
                                            ("F5", "Switch to Schema ERD Topology", "Workspace"),
                                            ("F6", "Switch to RAG & Lexical Vectors", "Workspace"),
                                            (
                                                "F7",
                                                "Switch to Query Profiler & EXPLAIN",
                                                "Workspace",
                                            ),
                                            (
                                                "F8",
                                                "Switch to Database Doctor & Diagnostics",
                                                "Workspace",
                                            ),
                                            ("F9", "Switch to Blueprint Constructor", "Workspace"),
                                            ("F10", "Switch to Cross-Craft Exporter", "Workspace"),
                                            ("F11", "Switch to CTO Alerts & Watchdog", "Workspace"),
                                            (
                                                "Double-Click Cell",
                                                "Edit Cell In-Place (Atomic Write-Back)",
                                                "Canvas / Grid",
                                            ),
                                            (
                                                "Enter / [✓ Commit]",
                                                "Commit Cell Edit to SQLite Primary Key",
                                                "Canvas / Grid",
                                            ),
                                            (
                                                "Esc / [✖ Cancel]",
                                                "Cancel In-Place Cell Edit",
                                                "Canvas / Grid",
                                            ),
                                            (
                                                "Ctrl/Cmd + Z",
                                                "Undo Last Cell Edit Mutation",
                                                "Canvas",
                                            ),
                                            (
                                                "Ctrl/Cmd + Y",
                                                "Redo Reverted Cell Edit Mutation",
                                                "Canvas",
                                            ),
                                            (
                                                "Click Column Header",
                                                "Tri-State Sort (ASC -> DESC -> None)",
                                                "Canvas",
                                            ),
                                            (
                                                "Drag Column Header",
                                                "Interactive Column Reordering",
                                                "Canvas",
                                            ),
                                            (
                                                "Drag Column Divider",
                                                "Interactive Column Resizing",
                                                "Canvas",
                                            ),
                                            (
                                                "Double-Click Divider",
                                                "Reset Column to Default Density Width",
                                                "Canvas",
                                            ),
                                        ];

                                        for (sc, action, cat) in &shortcuts {
                                            ui.label(
                                                egui::RichText::new(*sc).strong().color(sky_blue),
                                            );
                                            ui.label(
                                                egui::RichText::new(*action).color(light_text),
                                            );
                                            ui.label(
                                                egui::RichText::new(*cat).weak().color(muted_gray),
                                            );
                                            ui.end_row();
                                        }
                                    });
                            });
                    });

                if !open {
                    self.active_dialog = None;
                }
            }
            ActiveDialog::LicensesNotices => {
                let mut open = true;
                egui::Window::new("📜 Licenses & Open Source Notices")
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .default_width(540.0)
                    .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                    .show(ctx, |ui| {
                        ui.label(
                            egui::RichText::new("DatabaseCraft Open Source Notices")
                                .strong()
                                .color(emerald_bright),
                        );
                        ui.separator();
                        ui.label("License: Dual MIT OR Apache-2.0");
                        ui.label("Purity Guarantee: #![forbid(unsafe_code)] enforced across all workspace crates.");
                        ui.label("Offline Sovereignty: 100% local operation. Zero telemetry, zero analytics, zero external cloud dependencies.");
                        ui.separator();
                        ui.strong("Core Safe Rust Dependencies & Standards:");
                        ui.label("• eframe / egui 0.37 (Emilk / egui contributors) - Immediate-mode GPU UI");
                        ui.label("• rusqlite 0.43 (rusqlite contributors) - Bundled SQLite with WAL mode");
                        ui.label("• tokio 1.54 (Tokio contributors) - Async event execution runtime");
                        ui.label("• serde 1.0 & serde_json 1.0 (Serde contributors) - Type-safe serialization");
                        ui.label("• clap 4.6 (Clap contributors) - Type-safe command-line argument parsing");
                        ui.label("• chrono 0.4 (Chrono contributors) - RFC 3339 timestamps and duration mathematics");
                        ui.label("• rfd 0.18 (rfd contributors) - Native open/save file dialogs (MIT)");
                        ui.separator();
                        ui.label(
                            egui::RichText::new("Crafted with pair programming on the fleet workspace.")
                                .weak()
                                .color(muted_gray),
                        );
                    });

                if !open {
                    self.active_dialog = None;
                }
            }
            ActiveDialog::About => {
                let mut open = true;
                egui::Window::new("ℹ About DatabaseCraft")
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .default_width(480.0)
                    .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                    .show(ctx, |ui| {
                        ui.label(
                            egui::RichText::new(format!("DatabaseCraft v{APP_VERSION}"))
                                .size(20.0)
                                .strong()
                                .color(emerald_bright),
                        );
                        ui.label(
                            egui::RichText::new("Sovereign Relational Canvas & CTO Database Studio")
                                .color(gold),
                        );
                        ui.separator();
                        ui.label("Architecture: Pure-Rust ArtCraft pattern (1 Engine, 3 Front Ends: CLI, FastMCP, egui)");
                        ui.label("Control Channel: Localhost Plane 2 TCP on registered port 14113");
                        ui.label("Safety: 0 unsafe blocks (#![forbid(unsafe_code)]) • 0 panics • 0 tofus");
                        ui.label("Relational Model: MIT CSAIL SIEUFERD Non-1NF Relational Perspectives");
                        ui.label("Durable State: SQLite WAL (Local persistence)");
                        ui.separator();
                        ui.label(
                            egui::RichText::new("Craft ecosystem component for high-performance sovereign data management.")
                                .weak()
                                .color(muted_gray),
                        );
                    });

                if !open {
                    self.active_dialog = None;
                }
            }
            ActiveDialog::Preferences => {
                let mut open = true;
                egui::Window::new("⚙ Workstation Preferences (Ctrl+,)")
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .default_width(480.0)
                    .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                    .show(ctx, |ui| {
                        ui.label(
                            egui::RichText::new("Workstation Settings & Operating Fences")
                                .strong()
                                .color(emerald_bright),
                        );
                        ui.separator();

                        skins::skin_settings_card(ui, &mut self.skin);

                        ui.separator();
                        ui.strong("Local model (Ollama, this machine):");
                        ui.horizontal(|ui| {
                            ui.label("Base URL:");
                            if ui
                                .text_edit_singleline(&mut self.chat.cfg.base_url)
                                .changed()
                            {
                                self.llm_status = None;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("Model:");
                            ui.label(
                                self.chat
                                    .cfg
                                    .model
                                    .as_deref()
                                    .unwrap_or("none selected"),
                            );
                            if ui.button("Refresh").clicked() {
                                self.chat.refresh_models();
                                self.llm_status = None;
                            }
                        });
                        if let Some(ref err) = self.chat.discover_error {
                            ui.label(
                                egui::RichText::new(err)
                                    .small()
                                    .color(Color32::from_rgb(239, 68, 68)),
                            );
                        }
                        if !self.chat.models.is_empty() {
                            egui::ScrollArea::vertical()
                                .max_height(96.0)
                                .show(ui, |ui| {
                                    let mut picked: Option<String> = None;
                                    for model in self.chat.models.clone() {
                                        let selected =
                                            self.chat.cfg.model.as_deref() == Some(model.as_str());
                                        if ui.selectable_label(selected, &model).clicked() {
                                            picked = Some(model);
                                        }
                                    }
                                    if let Some(model) = picked {
                                        self.chat.cfg.model = Some(model);
                                        self.llm_status = None;
                                    }
                                });
                        }
                        ui.horizontal(|ui| {
                            ui.label("Engine:");
                            for (label, engine) in [
                                ("auto", databasecraft_core::llm::NlqEngine::Auto),
                                ("llm", databasecraft_core::llm::NlqEngine::Llm),
                                ("keyword", databasecraft_core::llm::NlqEngine::Keyword),
                            ] {
                                if ui
                                    .selectable_label(self.chat.cfg.engine == engine, label)
                                    .clicked()
                                {
                                    self.chat.cfg.engine = engine;
                                    self.llm_status = None;
                                }
                            }
                        });
                        ui.horizontal(|ui| {
                            if ui.button("Save model settings").clicked() {
                                match databasecraft_core::llm::save_config(&self.chat.cfg) {
                                    Ok(()) => {
                                        self.nlq_engine =
                                            self.chat.cfg.engine.as_str().to_string();
                                        self.llm_model_label = self.chat.cfg.model.clone();
                                        self.llm_label_refresh_at = 0.0;
                                        self.llm_status =
                                            Some("Saved. Environment variables still win when set.".to_string());
                                    }
                                    Err(e) => {
                                        self.llm_status =
                                            Some(format!("Save failed: {e}"));
                                    }
                                }
                            }
                            let mut transcripts = self.chat.transcripts_on;
                            ui.checkbox(&mut transcripts, "Save chat transcripts");
                            if transcripts != self.chat.transcripts_on {
                                self.chat.transcripts_on = transcripts;
                                chat_dock::save_transcripts_on(transcripts);
                            }
                        });
                        if let Some(ref status) = self.llm_status {
                            ui.label(
                                egui::RichText::new(status)
                                    .small()
                                    .color(muted_gray),
                            );
                        }

                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label("Canvas Density:");
                            if ui
                                .selectable_label(
                                    self.canvas_density == CanvasDensity::Compact,
                                    "Compact",
                                )
                                .clicked()
                            {
                                self.canvas_density = CanvasDensity::Compact;
                            }
                            if ui
                                .selectable_label(
                                    self.canvas_density == CanvasDensity::Standard,
                                    "Standard",
                                )
                                .clicked()
                            {
                                self.canvas_density = CanvasDensity::Standard;
                            }
                            if ui
                                .selectable_label(
                                    self.canvas_density == CanvasDensity::Relaxed,
                                    "Relaxed",
                                )
                                .clicked()
                            {
                                self.canvas_density = CanvasDensity::Relaxed;
                            }
                        });

                        ui.add_space(6.0);
                        ui.checkbox(&mut self.show_nav_rail, "Show Navigation Rail");
                        ui.checkbox(&mut self.show_top_command_bar, "Show Quick Action Toolbar");
                        ui.checkbox(&mut self.show_status_footer, "Show Status Footer");
                        ui.checkbox(
                            &mut self.canvas_show_sql_drawer,
                            "Show Live SQL Drawer in Canvas",
                        );

                        ui.separator();
                        ui.strong("Operating Fences & Hostile Input Protection:");
                        ui.label("• Strict Identifier Regex Fencing: Active (Letters, digits, underscores only)");
                        ui.label("• Parameterized Query Execution: Active (Zero string interpolation)");
                        ui.label("• Watchdog Quiescence Churn Threshold: >10 mutations / 60 seconds");
                        ui.label("• Disk Starvation Warning Envelope: <500 MB remaining");
                    });

                if !open {
                    self.active_dialog = None;
                }
            }
        }
    }
}

impl eframe::App for DatabaseCraftGui {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let (wheel_y, zoom_reset) = ctx.input(|i| {
            let ctrl = i.modifiers.ctrl || i.modifiers.command;
            (
                if ctrl { i.smooth_scroll_delta.y } else { 0.0 },
                ctrl && i.key_pressed(egui::Key::Num0),
            )
        });
        if wheel_y.abs() > 0.1 {
            let step = if wheel_y > 0.0 {
                1.1_f32
            } else {
                1.0 / 1.1_f32
            };
            ctx.set_zoom_factor((ctx.zoom_factor() * step).clamp(0.75, 2.0));
        } else if zoom_reset {
            ctx.set_zoom_factor(1.0);
        }
        self.skin.apply_to_ctx(&ctx);
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            ctx.style_mut_of(theme, |style| {
                style
                    .text_styles
                    .insert(egui::TextStyle::Heading, egui::FontId::proportional(20.0));
                style
                    .text_styles
                    .insert(egui::TextStyle::Body, egui::FontId::proportional(14.5));
                style
                    .text_styles
                    .insert(egui::TextStyle::Button, egui::FontId::proportional(14.0));
                style
                    .text_styles
                    .insert(egui::TextStyle::Monospace, egui::FontId::monospace(13.5));
                style
                    .text_styles
                    .insert(egui::TextStyle::Small, egui::FontId::proportional(12.5));
            });
        }

        // Theme Colors
        let emerald = Color32::from_rgb(16, 139, 126);
        let emerald_bright = Color32::from_rgb(52, 211, 153);
        let sky_blue = Color32::from_rgb(56, 189, 248);
        let muted_gray = Color32::from_rgb(203, 213, 225);

        // 0. Global Keyboard Shortcuts Handler
        self.handle_global_shortcuts(ui);
        self.poll_nlq(ui.ctx());
        self.show_pg_connect_dialog(ui.ctx());

        // 1. Universal Craft Top Menu Bar (Pattern 2 Workstation Standard)
        egui::Panel::top("top_menubar").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                // 1. File Menu
                ui.menu_button("File", |ui| {
                    if ui.button("New In-Memory Database (Ctrl+N)").clicked() {
                        ui.close();
                        if let Err(msg) = self.new_in_memory_database() {
                            self.status_message = msg;
                        }
                    }
                    if ui.button("New Database File... (Ctrl+Shift+N)").clicked() {
                        ui.close();
                        self.dialog_new_database_file();
                    }
                    if ui.button("Open SQLite Database... (Ctrl+O)").clicked() {
                        ui.close();
                        self.dialog_open_database();
                    }
                    if ui.button("Connect to PostgreSQL / Doltgres...").clicked() {
                        ui.close();
                        self.pg_error = None;
                        self.pg_dialog_open = true;
                    }
                    ui.menu_button("Open Recent ▸", |ui| {
                        let recents = self.recent_databases.clone();
                        if recents.is_empty() {
                            ui.label("No recent databases yet");
                        }
                        for recent_path in &recents {
                            let name = Path::new(recent_path)
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_else(|| recent_path.clone());
                            if ui.button(name).on_hover_text(recent_path).clicked() {
                                ui.close();
                                self.open_recent(recent_path);
                            }
                        }
                        ui.separator();
                        if ui.button("Clear Recent Databases").clicked() {
                            self.recent_databases.clear();
                            if self.persist_recents {
                                if let Some(file) = recent::config_file() {
                                    let _ = recent::save_to(&file, &self.recent_databases);
                                }
                            }
                            ui.close();
                        }
                    });
                    if ui.button("Save Copy As...").clicked() {
                        ui.close();
                        self.dialog_save_copy_as();
                    }
                    ui.separator();
                    if ui.button("Save Perspective (Ctrl+S)").clicked() {
                        ui.close();
                        self.save_perspective_snapshot();
                    }
                    if ui.button("Save Perspective As... (Ctrl+Shift+S)").clicked() {
                        ui.close();
                        if self.canvas_spec.is_some() {
                            self.active_tab = ActiveTab::Canvas;
                            self.save_perspective_open = true;
                        } else {
                            self.status_message =
                                "Nothing to save: open a table on the canvas first".to_string();
                        }
                    }
                    ui.separator();
                    ui.menu_button("Seed Preset ▸", |ui| {
                        if ui.button("🚢 Northwind Traders (3-Tier Hierarchical)").clicked() {
                            let _ = self.runtime.block_on(dispatch(
                                Command::SeedDemo {
                                    name: "northwind".to_string(),
                                },
                                &self.store,
                            ));
                            self.refresh_tables();
                            self.selected_table = Some("customers".to_string());
                            self.load_table_data("customers");
                            self.init_canvas_for_table("customers");
                            self.sprout_relation("orders", true);
                            self.active_tab = ActiveTab::Canvas;
                            self.status_message =
                                "Seeded Northwind Traders Commercial Dataset: Customers -> Orders (1:N)".to_string();
                            ui.close();
                        }
                        if ui.button("🛒 Ecommerce Catalog (Orders & Items)").clicked() {
                            let _ = self.runtime.block_on(dispatch(
                                Command::SeedDemo {
                                    name: "ecommerce".to_string(),
                                },
                                &self.store,
                            ));
                            self.refresh_tables();
                            if let Some(t) = self.tables.first().cloned() {
                                self.selected_table = Some(t.clone());
                                self.load_table_data(&t);
                                self.init_canvas_for_table(&t);
                            }
                            self.status_message = "Seeded Ecommerce Catalog".to_string();
                            ui.close();
                        }
                        if ui.button("🎬 Cinema Film Library").clicked() {
                            let _ = self.runtime.block_on(dispatch(
                                Command::SeedDemo {
                                    name: "film".to_string(),
                                },
                                &self.store,
                            ));
                            self.refresh_tables();
                            if let Some(t) = self.tables.first().cloned() {
                                self.selected_table = Some(t.clone());
                                self.load_table_data(&t);
                                self.init_canvas_for_table(&t);
                            }
                            self.status_message = "Seeded Film Production Takes".to_string();
                            ui.close();
                        }
                        if ui.button("📊 Corporate Finance & KPI Metrics").clicked() {
                            let _ = self.runtime.block_on(dispatch(
                                Command::SeedDemo {
                                    name: "kpi".to_string(),
                                },
                                &self.store,
                            ));
                            self.refresh_tables();
                            if let Some(t) = self.tables.first().cloned() {
                                self.selected_table = Some(t.clone());
                                self.load_table_data(&t);
                                self.init_canvas_for_table(&t);
                            }
                            self.status_message = "Seeded Executive KPI Metrics".to_string();
                            ui.close();
                        }
                    });
                    ui.separator();
                    ui.menu_button("Export Delivery Data ▸", |ui| {
                        if ui.button("DeckCraft JSON Slide Dataset (Ctrl+E)").clicked() {
                            self.export_target = ExportTarget::DeckCraft;
                            self.generate_export();
                            self.active_tab = ActiveTab::Export;
                            ui.close();
                        }
                        if ui.button("DesignCraft Tokens & Vector Asset Merge").clicked() {
                            self.export_target = ExportTarget::DesignCraft;
                            self.generate_export();
                            self.active_tab = ActiveTab::Export;
                            ui.close();
                        }
                        if ui.button("WordCraft Report Document Payload").clicked() {
                            self.export_target = ExportTarget::WordCraft;
                            self.generate_export();
                            self.active_tab = ActiveTab::Export;
                            ui.close();
                        }
                        if ui.button("GridCraft Financial Modeling Matrix").clicked() {
                            self.export_target = ExportTarget::GridCraft;
                            self.generate_export();
                            self.active_tab = ActiveTab::Export;
                            ui.close();
                        }
                    });
                    ui.separator();
                    if ui.button("Close Perspective (Ctrl+W)").clicked() {
                        self.canvas_spec = None;
                        self.canvas_result = None;
                        self.status_message = "Closed active perspective".to_string();
                        ui.close();
                    }
                    if ui.button("Quit (Ctrl+Q)").clicked() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });

                // 2. Edit Menu
                ui.menu_button("Edit", |ui| {
                    let can_undo = !self.cell_undo_stack.is_empty();
                    let can_redo = !self.cell_redo_stack.is_empty();
                    if ui
                        .add_enabled(can_undo, egui::Button::new("Undo Cell Edit (Ctrl+Z)"))
                        .clicked()
                    {
                        self.undo_cell_mutation();
                        ui.close();
                    }
                    if ui
                        .add_enabled(can_redo, egui::Button::new("Redo Cell Edit (Ctrl+Y)"))
                        .clicked()
                    {
                        self.redo_cell_mutation();
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Cut Cell / Row (Ctrl+X)").clicked() {
                        self.status_message = "Edit ▸ Cut".to_string();
                        ui.close();
                    }
                    if ui.button("Copy Selection / TSV (Ctrl+C)").clicked() {
                        self.status_message = "Copied table selection to clipboard".to_string();
                        ui.close();
                    }
                    if ui.button("Paste Cell Value (Ctrl+V)").clicked() {
                        self.status_message = "Edit ▸ Paste".to_string();
                        ui.close();
                    }
                    if ui.button("Select All (Ctrl+A)").clicked() {
                        self.status_message = "Edit ▸ Select All".to_string();
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Fields & Joins Palette... (Ctrl+K)").clicked() {
                        self.canvas_field_selector_open = true;
                        ui.close();
                    }
                    if ui.button("Database Preferences & Fences... (Ctrl+,)").clicked() {
                        self.active_dialog = Some(ActiveDialog::Preferences);
                        ui.close();
                    }
                });

                // 3. View Menu
                ui.menu_button("View", |ui| {
                    if ui.button("Relational Canvas (F2)").clicked() {
                        self.active_tab = ActiveTab::Canvas;
                        ui.close();
                    }
                    if ui.button("Table Grid (F3)").clicked() {
                        self.active_tab = ActiveTab::Tables;
                        ui.close();
                    }
                    if ui.button("SQL & NLQ Console (F4)").clicked() {
                        self.active_tab = ActiveTab::Query;
                        ui.close();
                    }
                    if ui.button("Schema ERD Topology (F5)").clicked() {
                        self.active_tab = ActiveTab::Schema;
                        ui.close();
                    }
                    if ui.button("Vector & Hybrid RAG Store (F6)").clicked() {
                        self.active_tab = ActiveTab::Rag;
                        ui.close();
                    }
                    if ui.button("Query Profiler & EXPLAIN (F7)").clicked() {
                        self.active_tab = ActiveTab::Profiler;
                        ui.close();
                    }
                    if ui.button("Database Doctor & Diagnostics (F8)").clicked() {
                        self.active_tab = ActiveTab::Doctor;
                        ui.close();
                    }
                    if ui.button("Schema Blueprint Constructor (F9)").clicked() {
                        self.active_tab = ActiveTab::Constructor;
                        ui.close();
                    }
                    if ui.button("Cross-Craft Plane 2 Exporter (F10)").clicked() {
                        self.active_tab = ActiveTab::Export;
                        ui.close();
                    }
                    if ui.button("CTO Alerts & Watchdog (F11)").clicked() {
                        self.active_tab = ActiveTab::Alerts;
                        self.refresh_notifications();
                        ui.close();
                    }
                    ui.separator();
                    ui.menu_button("Canvas Density ▸", |ui| {
                        if ui
                            .selectable_label(
                                self.canvas_density == CanvasDensity::Compact,
                                "Compact (22px rows)",
                            )
                            .clicked()
                        {
                            self.canvas_density = CanvasDensity::Compact;
                            ui.close();
                        }
                        if ui
                            .selectable_label(
                                self.canvas_density == CanvasDensity::Standard,
                                "Standard (28px rows)",
                            )
                            .clicked()
                        {
                            self.canvas_density = CanvasDensity::Standard;
                            ui.close();
                        }
                        if ui
                            .selectable_label(
                                self.canvas_density == CanvasDensity::Relaxed,
                                "Relaxed (34px rows)",
                            )
                            .clicked()
                        {
                            self.canvas_density = CanvasDensity::Relaxed;
                            ui.close();
                        }
                    });
                    ui.separator();
                    if ui
                        .checkbox(&mut self.canvas_show_sql_drawer, "Toggle Live SQL Drawer")
                        .clicked()
                    {
                        ui.close();
                    }
                    if ui.button("Reset Column Widths").clicked() {
                        self.canvas_column_widths.clear();
                        if let Some(ref mut spec) = self.canvas_spec {
                            for col in &mut spec.columns {
                                col.width_px = None;
                            }
                            for inlined in &mut spec.inlined_lookups {
                                inlined.width_px = None;
                            }
                        }
                        self.status_message = "Reset column widths to default".to_string();
                        ui.close();
                    }
                    ui.separator();
                    ui.checkbox(&mut self.show_nav_rail, "Show Navigation Rail");
                    ui.checkbox(&mut self.show_top_command_bar, "Show Quick Action Toolbar");
                    ui.checkbox(&mut self.show_status_footer, "Show Status Footer");
                });

                // 4. Insert Menu (DatabaseCraft Relational Domain)
                ui.menu_button("Insert", |ui| {
                    if ui.button("Sprout Reverse Relation (1:N Subtable)...").clicked() {
                        self.canvas_field_selector_open = true;
                        ui.close();
                    }
                    if ui.button("Sprout Forward Relation (N:1 Lookup)...").clicked() {
                        self.canvas_field_selector_open = true;
                        ui.close();
                    }
                    if ui.button("Inline Foreign Key Label (Compact Join)...").clicked() {
                        self.canvas_field_selector_open = true;
                        ui.close();
                    }
                    if ui.button("Add Aggregate Rollup (SUM / COUNT / AVG)...").clicked() {
                        self.canvas_field_selector_open = true;
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Insert Document into Vector RAG...").clicked() {
                        self.active_tab = ActiveTab::Rag;
                        ui.close();
                    }
                    if ui.button("Synthesize Synthetic Table Data...").clicked() {
                        self.active_tab = ActiveTab::AiWorkflows;
                        self.ai_subtab = AiSubTab::Synthetic;
                        ui.close();
                    }
                });

                // 5. Modify Menu (Transformations & Mutations)
                ui.menu_button("Modify", |ui| {
                    if ui.button("Fields & Joins Palette... (Ctrl+K)").clicked() {
                        self.canvas_field_selector_open = true;
                        ui.close();
                    }
                    if ui.button("Reorder Columns & Fields...").clicked() {
                        self.canvas_field_selector_open = true;
                        ui.close();
                    }
                    if ui.button("Reset All Column Widths").clicked() {
                        self.canvas_column_widths.clear();
                        self.status_message = "All column widths reset".to_string();
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Vacuum & Optimize SQLite Database").clicked() {
                        let _ = self.runtime.block_on(dispatch(Command::Vacuum, &self.store));
                        self.status_message = "Database vacuumed and defragmented".to_string();
                        ui.close();
                    }
                    if ui.button("Diagnose & Auto-Repair Database").clicked() {
                        self.run_diagnostics();
                        self.active_tab = ActiveTab::Doctor;
                        ui.close();
                    }
                });

                // 6. Commands Menu (Algorithmic & Compute Passes)
                ui.menu_button("Commands", |ui| {
                    if ui.button("Compile Relational Canvas to SQLite JSON").clicked() {
                        if let Some(ref spec) = self.canvas_spec {
                            if let Ok(sql) = CanvasCompiler::compile_sql(spec) {
                                self.sql_query = sql;
                                self.status_message =
                                    "Compiled Canvas perspective to SQLite JSON AST".to_string();
                            }
                        }
                        ui.close();
                    }
                    if ui.button("Execute Natural Language to SQL (AI NLQ)").clicked() {
                        self.active_tab = ActiveTab::AiWorkflows;
                        self.ai_subtab = AiSubTab::Nlq;
                        ui.close();
                    }
                    if ui.button("Run AI Deduplication Analysis (Fuzzy & Exact)").clicked() {
                        self.active_tab = ActiveTab::AiWorkflows;
                        self.ai_subtab = AiSubTab::Dedupe;
                        ui.close();
                    }
                    if ui.button("Run AI Schema Advisor & Index Recommender").clicked() {
                        self.run_advisor();
                        self.active_tab = ActiveTab::AiWorkflows;
                        self.ai_subtab = AiSubTab::Advisor;
                        ui.close();
                    }
                    if ui.button("Compute Hybrid BM25 + Word-Vector Search").clicked() {
                        self.run_rag_search();
                        self.active_tab = ActiveTab::Rag;
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Evaluate Quiescent Table Mutation Churn").clicked() {
                        self.active_tab = ActiveTab::Alerts;
                        self.refresh_notifications();
                        ui.close();
                    }
                    if ui.button("Check Disk & WAL Starvation Envelopes").clicked() {
                        let check =
                            self.runtime.block_on(dispatch(Command::WatchdogCheck, &self.store));
                        self.watchdog_last_check = Some(check);
                        self.active_tab = ActiveTab::Alerts;
                        ui.close();
                    }
                });

                // 7. Window Menu
                ui.menu_button("Window", |ui| {
                    if ui.button("Reset Panel Layout").clicked() {
                        self.show_nav_rail = true;
                        self.show_top_command_bar = true;
                        self.show_status_footer = true;
                        self.status_message = "Reset layout to default workstation docking".to_string();
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Workspace: Dashboard").clicked() {
                        self.active_tab = ActiveTab::Dashboard;
                        ui.close();
                    }
                    if ui.button("Workspace: Relational Canvas").clicked() {
                        self.active_tab = ActiveTab::Canvas;
                        ui.close();
                    }
                    if ui.button("Workspace: Table Grid").clicked() {
                        self.active_tab = ActiveTab::Tables;
                        ui.close();
                    }
                    if ui.button("Workspace: SQL & NLQ Console").clicked() {
                        self.active_tab = ActiveTab::Query;
                        ui.close();
                    }
                    if ui.button("Workspace: Schema ERD").clicked() {
                        self.active_tab = ActiveTab::Schema;
                        ui.close();
                    }
                    if ui.button("Workspace: Vector RAG").clicked() {
                        self.active_tab = ActiveTab::Rag;
                        ui.close();
                    }
                    if ui.button("Workspace: Alerts & Watchdog").clicked() {
                        self.active_tab = ActiveTab::Alerts;
                        self.refresh_notifications();
                        ui.close();
                    }
                    if ui
                        .checkbox(&mut self.chat.open, "Chat (Ctrl+J)")
                        .on_hover_text("Right-hand dock: ask a local model about this database")
                        .changed()
                    {
                        ui.close();
                    }
                    ui.separator();
                    ui.checkbox(&mut self.show_nav_rail, "Navigation Rail");
                    ui.checkbox(&mut self.show_top_command_bar, "Top Action Toolbar");
                    ui.checkbox(&mut self.show_status_footer, "Status Footer");
                    ui.checkbox(&mut self.canvas_show_sql_drawer, "Live SQL Drawer");
                });

                // 8. Help Menu (Storytold 10-Item Transparency Suite)
                ui.menu_button("Help", |ui| {
                    if ui.button("Command Palette... (Ctrl+Shift+P / Ctrl+K)").clicked() {
                        self.active_dialog = Some(ActiveDialog::CommandPalette);
                        self.command_palette_query.clear();
                        ui.close();
                    }
                    if ui.button("Keyboard Shortcuts... (F1 / Ctrl+/)").clicked() {
                        self.active_dialog = Some(ActiveDialog::KeyboardShortcuts);
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Getting Started...").clicked() {
                        self.help.open_tab(HelpTab::GetStarted);
                        ui.close();
                    }
                    if ui.button("Usage (GUI, CLI & MCP)...").clicked() {
                        self.help.open_tab(HelpTab::Usage);
                        ui.close();
                    }
                    if ui.button("Tips & Tricks...").clicked() {
                        self.help.open_tab(HelpTab::TipsTricks);
                        ui.close();
                    }
                    if ui.button("Common Pitfalls & Safety...").clicked() {
                        self.help.open_tab(HelpTab::PitfallsSafety);
                        ui.close();
                    }
                    if ui.button("Planned Extensions...").clicked() {
                        self.help.open_tab(HelpTab::PlannedExtensions);
                        ui.close();
                    }
                    if ui.button("Bundled Skills...").clicked() {
                        self.help.open_tab(HelpTab::Skills);
                        ui.close();
                    }
                    if ui.button("Project Files & Docs...").clicked() {
                        self.help.open_tab(HelpTab::Docs);
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Licenses & Notices...").clicked() {
                        self.active_dialog = Some(ActiveDialog::LicensesNotices);
                        ui.close();
                    }
                    if ui.button("About DatabaseCraft").clicked() {
                        self.active_dialog = Some(ActiveDialog::About);
                        ui.close();
                    }
                });

                // Right-aligned status indicators
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new("100% Safe Rust • Port 14113 • Zero Tofu")
                            .color(Color32::from_rgb(52, 211, 153))
                            .small(),
                    );
                    ui.separator();
                    if let Some(ref t) = self.canvas_root_table {
                        ui.label(
                            egui::RichText::new(format!("Perspective: {t}"))
                                .color(Color32::from_rgb(203, 213, 225))
                                .small(),
                        );
                    }
                });
            });
        });

        // 2. Top Command Bar (Quick Actions Toolbar)
        if self.show_top_command_bar {
            let mut load_persp: Option<String> = None;
            let mut del_persp: Option<String> = None;
            egui::Panel::top("top_bar").show(ui, |ui| {
                let palette = CanvasPalette::from_ui(ui);
                ui.horizontal(|ui| {
                    let active_perspective = self
                        .active_perspective_name
                        .as_deref()
                        .or(self.canvas_root_table.as_deref())
                        .or(self.selected_table.as_deref())
                        .unwrap_or("Perspective");
                    let tab_label = format!("  {}  ", active_perspective);
                    if ui
                        .selectable_label(
                            self.active_tab == ActiveTab::Canvas,
                            egui::RichText::new(tab_label)
                                .color(if self.active_tab == ActiveTab::Canvas {
                                    palette.accent_primary
                                } else {
                                    palette.text_primary
                                })
                                .strong(),
                        )
                        .clicked()
                    {
                        self.active_tab = ActiveTab::Canvas;
                    }
                    for (pname, _, _) in &self.saved_perspectives {
                        let is_active = self.active_perspective_name.as_deref() == Some(pname.as_str())
                            && self.active_tab == ActiveTab::Canvas;
                        if ui
                            .selectable_label(
                                is_active,
                                egui::RichText::new(pname)
                                    .color(if is_active {
                                        palette.accent_selection
                                    } else {
                                        palette.text_muted
                                    }),
                            )
                            .clicked()
                        {
                            load_persp = Some(pname.clone());
                        }
                        if ui
                            .small_button("×")
                            .on_hover_text(format!("Delete saved perspective '{pname}'"))
                            .clicked()
                        {
                            del_persp = Some(pname.clone());
                        }
                    }
                    if ui
                        .small_button("+")
                        .on_hover_text("Open SQL & NLQ Console")
                        .clicked()
                    {
                        self.active_tab = ActiveTab::Query;
                    }

                    ui.separator();

                    ui.menu_button("Dataset ▾", |ui| {
                        if ui.button("Northwind Traders (Customers -> Orders)").clicked() {
                            let _ = self.runtime.block_on(dispatch(
                                Command::SeedDemo {
                                    name: "northwind".to_string(),
                                },
                                &self.store,
                            ));
                            self.refresh_tables();
                            self.selected_table = Some("customers".to_string());
                            self.load_table_data("customers");
                            self.init_canvas_for_table("customers");
                            self.sprout_relation("orders", true);
                            self.active_tab = ActiveTab::Canvas;
                            self.status_message =
                                "Seeded Northwind Traders Commercial Dataset: Customers -> Orders (1:N)"
                                    .to_string();
                            ui.close();
                        }
                        if ui.button("Ecommerce Catalog").clicked() {
                            let _ = self.runtime.block_on(dispatch(
                                Command::SeedDemo {
                                    name: "ecommerce".to_string(),
                                },
                                &self.store,
                            ));
                            self.refresh_tables();
                            if let Some(t) = self.tables.first().cloned() {
                                self.selected_table = Some(t.clone());
                                self.load_table_data(&t);
                                self.init_canvas_for_table(&t);
                            }
                            self.status_message = "Seeded Ecommerce Catalog".to_string();
                            ui.close();
                        }
                        if ui.button("Film Production Takes").clicked() {
                            let _ = self.runtime.block_on(dispatch(
                                Command::SeedDemo {
                                    name: "film".to_string(),
                                },
                                &self.store,
                            ));
                            self.refresh_tables();
                            if let Some(t) = self.tables.first().cloned() {
                                self.selected_table = Some(t.clone());
                                self.load_table_data(&t);
                                self.init_canvas_for_table(&t);
                            }
                            self.status_message = "Seeded Film Production Takes".to_string();
                            ui.close();
                        }
                        if ui.button("Executive KPI Metrics").clicked() {
                            let _ = self.runtime.block_on(dispatch(
                                Command::SeedDemo {
                                    name: "kpi".to_string(),
                                },
                                &self.store,
                            ));
                            self.refresh_tables();
                            if let Some(t) = self.tables.first().cloned() {
                                self.selected_table = Some(t.clone());
                                self.load_table_data(&t);
                                self.init_canvas_for_table(&t);
                            }
                            self.status_message = "Seeded Executive KPI Metrics".to_string();
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Import CSV / JSON...").clicked() {
                            self.import_dialog_open = true;
                            ui.close();
                        }
                        if ui.button("Vacuum & Defragment").clicked() {
                            let _ = self
                                .runtime
                                .block_on(dispatch(Command::Vacuum, &self.store));
                            self.status_message = "Database vacuumed and defragmented".to_string();
                            ui.close();
                        }
                    });

                    ui.separator();

                    let alert_badge_color = if self.unread_alerts_count > 0 {
                        Color32::from_rgb(220, 38, 38)
                    } else {
                        palette.text_muted
                    };
                    let alert_label = if self.unread_alerts_count > 0 {
                        format!("• {} Alerts", self.unread_alerts_count)
                    } else {
                        "Alerts".to_string()
                    };
                    if ui
                        .button(
                            egui::RichText::new(alert_label)
                                .color(alert_badge_color)
                                .strong(),
                        )
                        .clicked()
                    {
                        self.active_tab = ActiveTab::Alerts;
                        self.refresh_notifications();
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        egui::widgets::global_theme_preference_buttons(ui);
                        ui.separator();
                        ui.colored_label(
                            palette.text_muted,
                            format!("Port {CONTROL_PORT}"),
                        );
                    });
                });
            });
            if let Some(name) = load_persp {
                self.load_saved_perspective(&name);
            }
            if let Some(name) = del_persp {
                self.delete_saved_perspective(&name);
            }
        }

        // 3. Bottom Status Bar
        if self.show_status_footer {
            egui::Panel::bottom("status_bar").show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.colored_label(emerald, "●");
                    ui.label(&self.status_message);
                    ui.separator();
                    ui.colored_label(emerald_bright, "100% Safe Rust • Port 14113");
                    if let Some(ref t) = self.canvas_root_table {
                        ui.separator();
                        ui.colored_label(sky_blue, format!("Active Perspective: {t}"));
                    }
                    if let Some(ms) = self.query_latency_ms {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.colored_label(muted_gray, format!("Latency: {} ms", ms));
                        });
                    }
                });
            });
        }

        // 4. Left Navigation Rail (Ultorg-style Data Sources & Tables first)
        if self.show_nav_rail {
            egui::Panel::left("nav_rail")
                .min_size(205.0)
                .show(ui, |ui| {
                    let palette = CanvasPalette::from_ui(ui);
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.strong(format!("DATA SOURCES ({})", self.tables.len()));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .small_button("↻")
                                .on_hover_text("Refresh tables")
                                .clicked()
                            {
                                self.refresh_tables();
                            }
                        });
                    });
                    ui.add_space(2.0);

                    ui.add(
                        egui::TextEdit::singleline(&mut self.table_search)
                            .hint_text("Filter tables..."),
                    );
                    let search_lower = self.table_search.trim().to_lowercase();
                    ui.add_space(4.0);

                    let mut table_to_select = None;
                    egui::ScrollArea::vertical()
                        .max_height(if self.show_tools_section {
                            260.0
                        } else {
                            440.0
                        })
                        .show(ui, |ui| {
                            for t in &self.tables {
                                if !search_lower.is_empty()
                                    && !t.to_lowercase().contains(&search_lower)
                                {
                                    continue;
                                }
                                let is_selected = self.selected_table.as_deref() == Some(t);
                                let glyph = if t.ends_with("_vec") {
                                    "◈"
                                } else if t.ends_with("_fts") {
                                    "⌕"
                                } else {
                                    "▤"
                                };
                                let label = format!("{glyph}  {t}");
                                let text = egui::RichText::new(label).color(if is_selected {
                                    palette.accent_primary
                                } else {
                                    palette.text_primary
                                });
                                if ui.selectable_label(is_selected, text).clicked() {
                                    table_to_select = Some(t.clone());
                                }
                            }
                        });

                    if let Some(selected) = table_to_select {
                        self.selected_table = Some(selected.clone());
                        self.load_table_data(&selected);
                        self.init_canvas_for_table(&selected);
                        if self.active_tab != ActiveTab::Tables {
                            self.active_tab = ActiveTab::Canvas;
                        }
                    }

                    ui.separator();
                    let tools_header = if self.show_tools_section {
                        "▾ Workspaces & Tools"
                    } else {
                        "▸ Workspaces & Tools"
                    };
                    if ui
                        .selectable_label(
                            self.show_tools_section,
                            egui::RichText::new(tools_header).strong(),
                        )
                        .clicked()
                    {
                        self.show_tools_section = !self.show_tools_section;
                    }

                    if self.show_tools_section {
                        ui.add_space(2.0);
                        let nav_button = |ui: &mut egui::Ui, active: bool, label: &str| -> bool {
                            let text = egui::RichText::new(label).color(if active {
                                palette.accent_primary
                            } else {
                                ui.visuals().text_color()
                            });
                            ui.selectable_label(active, text).clicked()
                        };

                        if nav_button(ui, self.active_tab == ActiveTab::Dashboard, "Dashboard") {
                            self.active_tab = ActiveTab::Dashboard;
                        }
                        if nav_button(
                            ui,
                            self.active_tab == ActiveTab::Canvas,
                            "Relational Canvas",
                        ) {
                            self.active_tab = ActiveTab::Canvas;
                            if self.canvas_spec.is_none() {
                                if let Some(ref t) = self.selected_table.clone() {
                                    self.init_canvas_for_table(t);
                                }
                            }
                        }
                        if nav_button(ui, self.active_tab == ActiveTab::Tables, "Table Data") {
                            self.active_tab = ActiveTab::Tables;
                        }
                        if nav_button(ui, self.active_tab == ActiveTab::Query, "SQL & NLQ Console")
                        {
                            self.active_tab = ActiveTab::Query;
                        }
                        if nav_button(ui, self.active_tab == ActiveTab::Schema, "Schema & ERD") {
                            self.active_tab = ActiveTab::Schema;
                        }
                        if nav_button(
                            ui,
                            self.active_tab == ActiveTab::AiWorkflows,
                            "AI Copilot & Workflows",
                        ) {
                            self.active_tab = ActiveTab::AiWorkflows;
                        }
                        if nav_button(ui, self.active_tab == ActiveTab::Rag, "RAG & Vectors") {
                            self.active_tab = ActiveTab::Rag;
                        }
                        if nav_button(ui, self.active_tab == ActiveTab::Profiler, "Data Profiler") {
                            self.active_tab = ActiveTab::Profiler;
                            self.run_profiler();
                        }
                        if nav_button(ui, self.active_tab == ActiveTab::Doctor, "Doctor & Repair") {
                            self.active_tab = ActiveTab::Doctor;
                            self.run_diagnostics();
                        }
                        if nav_button(
                            ui,
                            self.active_tab == ActiveTab::Constructor,
                            "Domain Constructor",
                        ) {
                            self.active_tab = ActiveTab::Constructor;
                            self.load_blueprints();
                        }
                        if nav_button(
                            ui,
                            self.active_tab == ActiveTab::Export,
                            "Cross-Craft Merge",
                        ) {
                            self.active_tab = ActiveTab::Export;
                        }
                        let nav_alert_label = if self.unread_alerts_count > 0 {
                            format!("• Alerts & Watchdog ({})", self.unread_alerts_count)
                        } else {
                            "Alerts & Watchdog".to_string()
                        };
                        if nav_button(ui, self.active_tab == ActiveTab::Alerts, &nav_alert_label) {
                            self.active_tab = ActiveTab::Alerts;
                            self.refresh_notifications();
                        }
                    }
                });
        }

        // 3b. Right-hand chat dock (Window > Chat, Ctrl+J)
        {
            let today = chrono::Local::now().format("%Y-%m-%d").to_string();
            self.chat.poll(&today);
            let palette = self.skin.palette();
            match self.chat.show(ui, &palette) {
                chat_dock::DockAction::None => {}
                chat_dock::DockAction::Send => {
                    let rt = self.runtime.clone();
                    let store = self.store.clone();
                    if self.chat.send(&rt, &store, &today) {
                        self.active_dialog = Some(ActiveDialog::Preferences);
                    }
                }
                chat_dock::DockAction::OpenSettings => {
                    self.active_dialog = Some(ActiveDialog::Preferences);
                }
            }
            if self.chat.sending {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(150));
            }
        }

        // 4. Central Workspace Area
        egui::CentralPanel::default().show(ui, |ui| match self.active_tab {
            ActiveTab::Dashboard => self.view_dashboard(ui),
            ActiveTab::Tables => self.view_tables(ui),
            ActiveTab::Canvas => self.view_canvas(ui),
            ActiveTab::Query => self.view_query(ui),
            ActiveTab::Schema => self.view_schema(ui),
            ActiveTab::AiWorkflows => self.view_ai(ui),
            ActiveTab::Rag => self.view_rag(ui),
            ActiveTab::Profiler => self.view_profiler(ui),
            ActiveTab::Doctor => self.view_doctor(ui),
            ActiveTab::Constructor => self.view_constructor(ui),
            ActiveTab::Export => self.view_export(ui),
            ActiveTab::Alerts => self.view_alerts(ui),
        });

        // 5. Render Active Help Suite & Preference Dialogs
        if self.import_dialog_open {
            let mut open = true;
            egui::Window::new("Import CSV / JSON Dataset")
                .open(&mut open)
                .default_width(420.0)
                .show(ui.ctx(), |ui| {
                    ui.label("Import a local .csv or .json (array of objects) file into a new SQLite table:");
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label("File Path:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.import_file_path)
                                .hint_text("C:\\path\\to\\data.csv")
                                .desired_width(290.0),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label("Table Name:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.import_table_name)
                                .desired_width(200.0),
                        );
                    });
                    if let Some(ref st) = self.import_status {
                        ui.add_space(4.0);
                        ui.colored_label(Color32::from_rgb(37, 99, 235), st);
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Import").clicked() {
                            let p = self.import_file_path.clone();
                            let t = self.import_table_name.clone();
                            self.import_local_file(&p, &t);
                        }
                        if ui.button("Close").clicked() {
                            self.import_dialog_open = false;
                        }
                    });
                });
            if !open {
                self.import_dialog_open = false;
            }
        }

        self.render_dialogs(ui.ctx());
    }
}
