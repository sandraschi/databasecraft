//! Dashboard workspace tab: the app's front door.
//!
//! One glance answers: which database is open on which engine, how many
//! tables it holds, whether the watchdog has anything to say, and whether a
//! local model is ready for NLQ and chat. Every KPI card jumps somewhere
//! useful; nothing here is decoration.

use craft_biz_ui::skins::{luminous_kpi_grid, skin_card, status_led, HeroKpi, SkinPalette};
use eframe::egui::{self, RichText};

/// Everything the dashboard renders, assembled by the app each frame.
#[derive(Debug, Clone, Default)]
pub struct DashboardData {
    /// `sqlite`, `postgres` or `doltgres` (human label).
    pub engine_label: String,
    /// File name, `host/db` label, or `:memory:`.
    pub db_label: String,
    /// `Some(n)` when the open database has tables.
    pub table_count: Option<usize>,
    /// Active canvas perspective, when one is open.
    pub perspective: Option<String>,
    /// Unacknowledged watchdog/notification count.
    pub unacked_alerts: usize,
    /// Last watchdog check summary, when one ran.
    pub watchdog_line: Option<String>,
    /// Configured model, or `None` when no model is selected.
    pub llm_model: Option<String>,
    /// Real-file recent list (newest first).
    pub recent: Vec<String>,
}

/// KPI card positions in the grid, in render order.
pub const KPI_TABLES: usize = 0;
pub const KPI_CANVAS: usize = 1;
pub const KPI_ALERTS: usize = 2;
pub const KPI_MODEL: usize = 3;

/// Where a dashboard interaction goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DashboardAction {
    None,
    OpenTables,
    OpenCanvas,
    OpenQuery,
    OpenSchema,
    OpenAlerts,
    OpenNlq,
    OpenChat,
    OpenPreferences,
    OpenDatabase,
    NewDatabase,
    OpenRecent(String),
}

/// Translate a clicked KPI card into an action.
pub fn action_for_kpi(target: usize) -> DashboardAction {
    match target {
        KPI_TABLES => DashboardAction::OpenTables,
        KPI_CANVAS => DashboardAction::OpenCanvas,
        KPI_ALERTS => DashboardAction::OpenAlerts,
        KPI_MODEL => DashboardAction::OpenNlq,
        _ => DashboardAction::None,
    }
}

/// Draw the dashboard. Returns the first action the user took.
pub fn show_dashboard(
    ui: &mut egui::Ui,
    data: &DashboardData,
    palette: &SkinPalette,
) -> DashboardAction {
    let mut action = DashboardAction::None;

    ui.horizontal(|ui| {
        status_led(ui, palette.accent_ok);
        ui.label(
            RichText::new(tl!("Dashboard"))
                .size(22.0)
                .strong()
                .color(palette.text_primary),
        );
        ui.label(
            RichText::new(
                tlf!("{db} on {engine}", "db" => data.db_label, "engine" => data.engine_label),
            )
            .size(13.0)
            .color(palette.text_secondary),
        );
    });
    ui.add_space(8.0);

    let tables_value = data
        .table_count
        .map(|n| n.to_string())
        .unwrap_or_else(|| "-".to_string());
    let label_tables = tl!("Tables");
    let hint_tables = tl!("Open the Table Grid");
    let label_canvas = tl!("Relational Canvas");
    let hint_canvas = tl!("Open the Relational Canvas");
    let label_alerts = tl!("Watchdog alerts");
    let hint_alerts = tl!("Open Alerts and Watchdog");
    let label_model = tl!("Local model");
    let hint_model = tl!("Open the NLQ console");
    let kpis = [
        HeroKpi {
            label: &label_tables,
            value: tables_value,
            sub: data
                .perspective
                .clone()
                .unwrap_or_else(|| tl!("no perspective open")),
            accent: palette.accent_a,
            target_view: Some(KPI_TABLES),
            hint: &hint_tables,
        },
        HeroKpi {
            label: &label_canvas,
            value: if data.perspective.is_some() {
                tl!("open")
            } else {
                tl!("idle")
            },
            sub: tl!("nested views without row duplication"),
            accent: palette.accent_ok,
            target_view: Some(KPI_CANVAS),
            hint: &hint_canvas,
        },
        HeroKpi {
            label: &label_alerts,
            value: data.unacked_alerts.to_string(),
            sub: data
                .watchdog_line
                .clone()
                .unwrap_or_else(|| tl!("no check yet")),
            accent: if data.unacked_alerts > 0 {
                palette.accent_warn
            } else {
                palette.accent_ok
            },
            target_view: Some(KPI_ALERTS),
            hint: &hint_alerts,
        },
        HeroKpi {
            label: &label_model,
            value: data.llm_model.clone().unwrap_or_else(|| tl!("none")),
            sub: if data.llm_model.is_some() {
                tl!("NLQ and chat ready")
            } else {
                tl!("pick one in Settings")
            },
            accent: if data.llm_model.is_some() {
                palette.accent_ok
            } else {
                palette.accent_b
            },
            target_view: Some(KPI_MODEL),
            hint: &hint_model,
        },
    ];
    if let Some(target) = luminous_kpi_grid(ui, palette, &kpis) {
        action = action_for_kpi(target);
    }

    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        if ui.button(tl!("Open database")).clicked() {
            action = DashboardAction::OpenDatabase;
        }
        if ui.button(tl!("New in-memory")).clicked() {
            action = DashboardAction::NewDatabase;
        }
        if ui.button(tl!("SQL console")).clicked() {
            action = DashboardAction::OpenQuery;
        }
        if ui.button(tl!("Chat")).clicked() {
            action = DashboardAction::OpenChat;
        }
        if ui.button(tl!("Schema ERD")).clicked() {
            action = DashboardAction::OpenSchema;
        }
        if ui.button(tl!("Settings")).clicked() {
            action = DashboardAction::OpenPreferences;
        }
    });
    ui.add_space(8.0);

    ui.columns(2, |row| {
        row[0].vertical(|ui| {
            skin_card(ui, palette, |ui| {
                ui.label(
                    RichText::new(tl!("Recent databases"))
                        .strong()
                        .size(14.0)
                        .color(palette.text_primary),
                );
                ui.add_space(4.0);
                if data.recent.is_empty() {
                    ui.label(
                        RichText::new(tl!("No recent databases yet. Open a file to pin it here."))
                            .color(palette.text_secondary),
                    );
                }
                for path in &data.recent {
                    let name = std::path::Path::new(path)
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| path.clone());
                    if ui
                        .link(RichText::new(&name).color(palette.accent_a))
                        .on_hover_text(path)
                        .clicked()
                    {
                        action = DashboardAction::OpenRecent(path.clone());
                    }
                }
            });
        });
        row[1].vertical(|ui| {
            skin_card(ui, palette, |ui| {
                ui.label(
                    RichText::new(tl!("At a glance"))
                        .strong()
                        .size(14.0)
                        .color(palette.text_primary),
                );
                ui.add_space(4.0);
                glance_row(ui, palette, &tl!("Engine"), &data.engine_label);
                glance_row(ui, palette, &tl!("Database"), &data.db_label);
                glance_row(
                    ui,
                    palette,
                    &tl!("Alerts waiting"),
                    &data.unacked_alerts.to_string(),
                );
                if let Some(line) = &data.watchdog_line {
                    glance_row(ui, palette, &tl!("Watchdog"), line);
                }
                ui.add_space(2.0);
                ui.label(
                    RichText::new(tl!(
                        "Writes need confirmation. Passwords are never stored. Server targets skip SQLite-only tools and say so."
                    ))
                    .small()
                    .color(palette.text_secondary),
                );
            });
        });
    });

    action
}

fn glance_row(ui: &mut egui::Ui, palette: &SkinPalette, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(label)
                .size(12.5)
                .color(palette.text_secondary),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(value)
                    .size(12.5)
                    .strong()
                    .color(palette.text_primary),
            );
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kpi_targets_map_to_tabs() {
        assert_eq!(action_for_kpi(KPI_TABLES), DashboardAction::OpenTables);
        assert_eq!(action_for_kpi(KPI_CANVAS), DashboardAction::OpenCanvas);
        assert_eq!(action_for_kpi(KPI_ALERTS), DashboardAction::OpenAlerts);
        assert_eq!(action_for_kpi(KPI_MODEL), DashboardAction::OpenNlq);
        assert_eq!(action_for_kpi(99), DashboardAction::None);
    }
}
