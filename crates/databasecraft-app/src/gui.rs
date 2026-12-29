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

mod actions;
mod canvas_band;
mod canvas_bar;
mod canvas_edit;
mod canvas_grid;
mod canvas_headers;
mod canvas_row;
#[cfg(test)]
pub(crate) use canvas_row::row_key;
mod canvas_state;
mod cells;
mod files;
mod look;
mod panels;
mod schema_compare;
mod view_access;
mod view_ai;
mod view_alerts;
mod view_build;
mod view_canvas;
mod view_connections;
mod view_data;
mod view_doctor;
pub(crate) mod view_history;
mod view_ops;
mod view_search;
mod view_settings;

use databasecraft_core::canvas::{
    suggest_display_column, AggFunc, CanvasAggregation, CanvasColumn, CanvasFilter, CanvasFormula,
    CanvasInlinedLookup, CanvasNestedRelation, CanvasSort, CanvasSpec, FilterOp, TableRelations,
};
use databasecraft_core::notifications::{CraftNotification, NotificationSeverity};
use databasecraft_core::{dispatch, models::ExportTarget, Command, APP_VERSION};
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
use crate::said;
use craft_biz_ui::skins::{self, SkinState};

/// Embedded operator guide: the Help Center's tabbed content when installed.
pub(crate) const HELP_TEXT: &str = include_str!("../../../HELP.md");
/// Label of a database that is not a file; shown through [`DatabaseCraftGui::db_label`].
pub(crate) const IN_MEMORY: &str = "in-memory database";

/// Handle to the currently open database, shared between the GUI and the
/// control-port listener so both always talk to the same database.
pub type SharedStore = Arc<std::sync::RwLock<Arc<DatabaseStore>>>;

/// Path for display and the recent list, without the Windows `\\?\` verbatim prefix.
pub(crate) fn display_path(p: &Path) -> String {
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
    Connections,
    Tables,
    Canvas,
    Query,
    Search,
    History,
    Schema,
    AiWorkflows,
    Rag,
    Profiler,
    Doctor,
    Constructor,
    Export,
    Alerts,
    Settings,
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

use cells::*;

pub struct DatabaseCraftGui {
    pub store: Arc<DatabaseStore>,
    pub runtime: Arc<Runtime>,
    pub active_tab: ActiveTab,
    pub skin: SkinState,
    /// The shell's light or dark setting in the last frame.
    pub(crate) last_shell_dark: Option<bool>,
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
    /// A Doctor repair that deletes rows, waiting for confirmation.
    pub doctor_confirm: Option<&'static str>,
    /// Saved connections (File > Saved Connections), and where they are kept.
    pub saved_connections: Vec<crate::connections::SavedConnection>,
    pub connections_file: Option<std::path::PathBuf>,
    pub(crate) conn_checks: std::collections::HashMap<String, view_connections::ConnCheck>,
    /// What the open database is, if it can be saved (a file or a server).
    pub current_target: Option<crate::connections::Target>,
    pub conn_new_name: String,
    /// Last schema comparison (Schema view) and the server URL typed for it.
    pub schema_diff_result: Option<Value>,
    pub schema_diff_url: String,
    /// Search view: words, table filter (None = all), last result.
    pub search_text: String,
    pub search_table: Option<String>,
    pub search_result: Option<Value>,
    pub history: view_history::HistoryState,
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
    pub recent_databases: Vec<String>,
    pub selected_cell: Option<(String, usize, String)>,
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
    // File > Import Access Database
    pub access: view_access::AccessImport,
    // Right-hand chat dock (local Ollama model, pure Q&A in v1)
    pub chat: chat_dock::ChatState,
    // Local model settings (Ollama URL, model, engine) persisted per user
    pub llm_status: Option<String>,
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
    /// libpq `sslmode`; empty means encrypt if the server offers it
    pub pg_tls: String,
    pub pg_ca_file: String,
    pub pg_error: Option<String>,
    // Shared craft shell: event bus, interface locale ("auto" or a code), last view the shell drew
    pub bus: craft_biz::bus::Bus,
    pub locale: String,
    pub last_shell_view: Option<usize>,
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
            last_shell_dark: None,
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
            doctor_confirm: None,
            saved_connections: Vec::new(),
            connections_file: None,
            conn_checks: std::collections::HashMap::new(),
            current_target: None,
            conn_new_name: String::new(),
            schema_diff_result: None,
            schema_diff_url: String::new(),
            search_text: String::new(),
            search_table: None,
            search_result: None,
            history: Default::default(),
            constructor_blueprint: "small_business".to_string(),
            constructor_seed: true,
            constructor_search: true,
            constructor_result: None,
            constructor_blueprints_list: None,
            rag_text: "Obsidian headphones".to_string(),
            rag_results: None,
            export_target: ExportTarget::DesignCraft,
            export_preview: None,
            status_message: format!("DatabaseCraft v{APP_VERSION}"),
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
            // Filled from the per-user recent list by `with_persisted_recents` (real files only).
            recent_databases: Vec::new(),
            selected_cell: None,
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
            access: Default::default(),
            chat: chat_dock::ChatState::default(),
            llm_status: None,
            current_db_label: IN_MEMORY.to_string(),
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
            pg_tls: String::new(),
            pg_ca_file: String::new(),
            pg_error: None,
            bus: craft_biz::bus::Bus::new(craft_biz::bus::Bus::default_root()),
            locale: crate::suite::load_locale(),
            last_shell_view: None,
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
}
