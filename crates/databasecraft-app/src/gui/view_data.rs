//! Dashboard, tables, SQL console and schema views.

use super::*;

impl DatabaseCraftGui {
    pub(crate) fn view_dashboard(&mut self, ui: &mut egui::Ui) {
        let palette = self.skin.palette();
        let now = ui.ctx().input(|i| i.time);
        if now >= self.llm_label_refresh_at {
            self.llm_label_refresh_at = now + 5.0;
            self.llm_model_label = databasecraft_core::llm::load_config().model;
        }
        let watchdog_line = self.watchdog_last_check.as_ref().and_then(|r| {
            let new_alerts = r.get("new_alerts_emitted").and_then(|v| v.as_u64())?;
            let total = r.get("total_unacknowledged").and_then(|v| v.as_u64())?;
            Some(tlf!("{new_alerts} new, {total} waiting", "new_alerts" => new_alerts, "total" => total))
        });
        let data = dashboard::DashboardData {
            engine_label: self.engine_label.clone(),
            db_label: self.db_label(),
            table_count: Some(self.tables.len()),
            perspective: self
                .active_perspective_name
                .clone()
                .or_else(|| self.canvas_root_table.clone()),
            unacked_alerts: self.unread_alerts_count,
            watchdog_line,
            llm_model: self.llm_model_label.clone(),
            recent: self.recent_databases.clone(),
        };
        match dashboard::show_dashboard(ui, &data, &palette) {
            dashboard::DashboardAction::None => {}
            dashboard::DashboardAction::OpenTables => {
                self.active_tab = ActiveTab::Tables;
            }
            dashboard::DashboardAction::OpenCanvas => {
                self.active_tab = ActiveTab::Canvas;
                if self.canvas_spec.is_none() {
                    if let Some(ref t) = self.selected_table.clone() {
                        self.init_canvas_for_table(t);
                    }
                }
            }
            dashboard::DashboardAction::OpenQuery => {
                self.active_tab = ActiveTab::Query;
            }
            dashboard::DashboardAction::OpenSchema => {
                self.active_tab = ActiveTab::Schema;
            }
            dashboard::DashboardAction::OpenAlerts => {
                self.active_tab = ActiveTab::Alerts;
                self.refresh_notifications();
            }
            dashboard::DashboardAction::OpenNlq => {
                self.active_tab = ActiveTab::AiWorkflows;
                self.ai_subtab = AiSubTab::Nlq;
            }
            dashboard::DashboardAction::OpenChat => {
                self.chat.open = true;
            }
            dashboard::DashboardAction::OpenPreferences => {
                self.active_tab = ActiveTab::Settings;
            }
            dashboard::DashboardAction::OpenDatabase => {
                self.dialog_open_database();
            }
            dashboard::DashboardAction::NewDatabase => {
                if let Err(msg) = self.new_in_memory_database() {
                    self.status_message = msg;
                }
            }
            dashboard::DashboardAction::OpenRecent(path) => {
                self.open_recent(&path);
            }
        }
    }

    pub(crate) fn view_tables(&mut self, ui: &mut egui::Ui) {
        let palette = self.skin.palette();
        let emerald_bright = palette.accent_ok;
        let sky_blue = palette.accent_a;
        let muted_gray = palette.text_secondary;
        ui.horizontal_wrapped(|ui| {
            ui.heading(tlf!(
                "Table: {table}",
                "table" => self.selected_table.clone().unwrap_or_else(|| tl!("None"))
            ));
            ui.add_space(8.0);
            if ui
                .button(
                    egui::RichText::new(tl!("✨ Open in Relational Canvas"))
                        .color(emerald_bright)
                        .strong(),
                )
                .clicked()
            {
                if let Some(ref t) = self.selected_table.clone() {
                    self.init_canvas_for_table(t);
                    self.active_tab = ActiveTab::Canvas;
                }
            }
            ui.add_space(16.0);
            ui.label(tl!("Search filter:"));
            ui.text_edit_singleline(&mut self.filter_text);
            if ui.button(tl!("⟳ Reload")).clicked() {
                if let Some(ref t) = self.selected_table.clone() {
                    self.load_table_data(t);
                }
            }
        });
        ui.separator();

        if let Some(ref res) = self.table_rows {
            if let (Some(cols), Some(rows)) = (res["columns"].as_array(), res["rows"].as_array()) {
                let filter_lower = self.filter_text.trim().to_lowercase();
                let filtered_rows: Vec<&Value> = if filter_lower.is_empty() {
                    rows.iter().collect()
                } else {
                    rows.iter()
                        .filter(|r| {
                            r.as_array().is_some_and(|cells| {
                                cells
                                    .iter()
                                    .any(|c| c.to_string().to_lowercase().contains(&filter_lower))
                            })
                        })
                        .collect()
                };

                ui.horizontal(|ui| {
                    ui.colored_label(
                        emerald_bright,
                        tlf!(
                            "Showing {shown} of {total} rows",
                            "shown" => filtered_rows.len(),
                            "total" => rows.len()
                        ),
                    );
                    ui.colored_label(
                        muted_gray,
                        tln!("• {n} column", "• {n} columns", cols.len()),
                    );
                });

                egui::ScrollArea::both().show(ui, |ui| {
                    egui::Grid::new("table_grid")
                        .striped(true)
                        .spacing(Vec2::new(14.0, 6.0))
                        .show(ui, |ui| {
                            ui.strong("#");
                            for col in cols {
                                ui.colored_label(emerald_bright, col.as_str().unwrap_or(""));
                            }
                            ui.end_row();

                            for (row_idx, row) in filtered_rows.iter().enumerate() {
                                ui.weak(format!("{}", row_idx + 1));
                                if let Some(cells) = row.as_array() {
                                    for cell in cells {
                                        if cell.is_null() {
                                            ui.colored_label(muted_gray, "[NULL]");
                                        } else if let Some(n) = cell.as_f64() {
                                            ui.colored_label(sky_blue, format!("{n}"));
                                        } else if let Some(s) = cell.as_str() {
                                            ui.label(s);
                                        } else {
                                            ui.label(cell.to_string());
                                        }
                                    }
                                    ui.end_row();
                                }
                            }
                        });
                });
            }
        } else {
            ui.label(tl!("Select a table from the left navigation rail or click Seed above to populate data."));
        }
    }

    pub(crate) fn view_query(&mut self, ui: &mut egui::Ui) {
        let palette = self.skin.palette();
        let emerald_bright = palette.accent_ok;
        let muted_gray = palette.text_secondary;
        let err_col = palette.accent_b;
        ui.heading(tl!("SQL & Natural Language Query Console"));
        ui.separator();

        // NLQ Assist Bar
        skins::skin_card(ui, &palette, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.strong(tl!("🤖 Ask in plain language:"));
                ui.add(egui::TextEdit::singleline(&mut self.nlq_prompt).desired_width(450.0));
                let busy = self.nlq_pending.is_some();
                if ui
                    .add_enabled(!busy, egui::Button::new(tl!("⚡ Translate to SQL")))
                    .clicked()
                {
                    self.run_nlq();
                }
                self.nlq_engine_picker(ui);
            });
            if let Some(res) = self.nlq_result.clone() {
                if res["success"] == true {
                    ui.horizontal(|ui| {
                        ui.colored_label(
                            emerald_bright,
                            tlf!(
                                "Target: {table}",
                                "table" => res["target_table"].as_str().unwrap_or("")
                            ),
                        );
                        ui.colored_label(
                            muted_gray,
                            format!("• {}", said(res["explanation"].as_str().unwrap_or(""))),
                        );
                    });
                    Self::nlq_engine_line(ui, &res, &palette);
                } else {
                    let err = res["error"]
                        .as_str()
                        .map(str::to_string)
                        .unwrap_or_else(|| tl!("unknown"));
                    ui.colored_label(err_col, tlf!("Error: {error}", "error" => err));
                }
            }
        });

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.button(tl!("▶ Run Query (Ctrl+Enter)")).clicked() {
                self.execute_sql();
            }
            ui.separator();
            ui.weak(tl!("Templates:"));
            if ui.small_button(tl!("SELECT *")).clicked() {
                if let Some(ref t) = self.selected_table {
                    self.sql_query = format!("SELECT * FROM \"{t}\" LIMIT 50;");
                }
            }
            if ui.small_button("COUNT(*)").clicked() {
                if let Some(ref t) = self.selected_table {
                    self.sql_query = format!("SELECT COUNT(*) AS total FROM \"{t}\";");
                }
            }
            if ui.small_button(tl!("GROUP BY")).clicked() {
                if let Some(ref t) = self.selected_table {
                    self.sql_query = format!("SELECT * FROM \"{t}\" GROUP BY 1 LIMIT 20;");
                }
            }
        });

        ui.add(
            egui::TextEdit::multiline(&mut self.sql_query)
                .font(egui::TextStyle::Monospace)
                .desired_rows(5)
                .desired_width(f32::INFINITY),
        );

        let mut export_csv = false;
        ui.separator();
        if let Some(ref res) = self.query_result {
            if res["success"] == true {
                if let (Some(cols), Some(rows)) =
                    (res["columns"].as_array(), res["rows"].as_array())
                {
                    ui.horizontal(|ui| {
                        ui.colored_label(
                            emerald_bright,
                            tln!("Result: {n} row", "Result: {n} rows", rows.len()),
                        );
                        ui.colored_label(
                            muted_gray,
                            tln!("• {n} column", "• {n} columns", cols.len()),
                        );
                        if ui.button(tl!("Export CSV...")).clicked() {
                            export_csv = true;
                        }
                    });

                    egui::ScrollArea::both().show(ui, |ui| {
                        egui::Grid::new("query_result_grid")
                            .striped(true)
                            .spacing(Vec2::new(12.0, 4.0))
                            .show(ui, |ui| {
                                for col in cols {
                                    ui.strong(col.as_str().unwrap_or(""));
                                }
                                ui.end_row();

                                for row in rows {
                                    if let Some(cells) = row.as_array() {
                                        for cell in cells {
                                            ui.label(cell.to_string());
                                        }
                                        ui.end_row();
                                    }
                                }
                            });
                    });
                }
            } else {
                ui.colored_label(
                    err_col,
                    tlf!("Query Error: {error}", "error" => res["error"]),
                );
            }
        }
        if export_csv {
            self.dialog_export_query_csv();
        }
    }

    pub(crate) fn view_schema(&mut self, ui: &mut egui::Ui) {
        let palette = self.skin.palette();
        let emerald_bright = palette.accent_ok;
        let sky_blue = palette.accent_a;
        let amber = palette.accent_warn;
        let muted_gray = palette.text_secondary;
        ui.horizontal(|ui| {
            ui.heading(tl!("Database Schema Inspector & Visual ERD"));
            ui.separator();
            if ui.button(tl!("🛡️ Run Index Advisor")).clicked() {
                self.active_tab = ActiveTab::AiWorkflows;
                self.ai_subtab = AiSubTab::Advisor;
                self.run_advisor();
            }
        });
        ui.separator();
        self.schema_compare_panel(ui);

        let full_schema = self.runtime.block_on(dispatch(
            Command::SchemaInspect { table: None },
            &self.store,
        ));

        egui::ScrollArea::vertical().show(ui, |ui| {
            if let Some(tables_arr) = full_schema["schema"]["tables"].as_array() {
                ui.horizontal_wrapped(|ui| {
                    for table in tables_arr {
                        skins::skin_card(ui, &palette, |ui| {
                            ui.vertical(|ui| {
                                ui.set_width(280.0);
                                let table_name = table["name"].as_str().unwrap_or("unnamed");
                                ui.horizontal(|ui| {
                                    ui.colored_label(emerald_bright, "📋");
                                    ui.strong(table_name);
                                    if let Some(cols) = table["columns"].as_array() {
                                        ui.weak(tln!("({n} col)", "({n} cols)", cols.len()));
                                    }
                                });
                                ui.separator();

                                if let Some(cols) = table["columns"].as_array() {
                                    for col in cols {
                                        ui.horizontal(|ui| {
                                            if col["pk"] == true {
                                                ui.colored_label(amber, tl!("🔑 PK"));
                                            }
                                            ui.label(col["name"].as_str().unwrap_or(""));
                                            ui.colored_label(
                                                muted_gray,
                                                col["data_type"].as_str().unwrap_or(""),
                                            );
                                            if col["notnull"] == true {
                                                ui.colored_label(amber, "*");
                                            }
                                        });
                                    }
                                }

                                if let Some(fks) = table["foreign_keys"].as_array() {
                                    if !fks.is_empty() {
                                        ui.separator();
                                        for fk in fks {
                                            let from = fk["from"].as_str().unwrap_or("");
                                            let target_tbl = fk["table"].as_str().unwrap_or("");
                                            let to = fk["to"].as_str().unwrap_or("");
                                            ui.colored_label(
                                                sky_blue,
                                                format!("↳ {from} → {target_tbl}({to})"),
                                            );
                                        }
                                    }
                                }
                            })
                        });
                        ui.add_space(8.0);
                    }
                });
            }
        });
    }
}
