//! Profiler and doctor views.

use super::*;

impl DatabaseCraftGui {
    pub(crate) fn view_profiler(&mut self, ui: &mut egui::Ui) {
        let emerald_bright = Color32::from_rgb(52, 211, 153);
        let sky_blue = Color32::from_rgb(56, 189, 248);
        let amber = Color32::from_rgb(245, 158, 11);
        let muted_gray = Color32::from_rgb(203, 213, 225);
        ui.horizontal(|ui| {
            ui.heading(tlf!(
                "Data Profiler & Quality Metrics: {table}",
                "table" => self.selected_table.clone().unwrap_or_else(|| tl!("None"))
            ));
            ui.separator();
            if ui.button(tl!("⟳ Re-profile")).clicked() {
                self.run_profiler();
            }
        });
        ui.separator();

        if let Some(ref res) = self.profiler_result {
            if res["success"] == true {
                let prof = &res["profile"];
                ui.colored_label(
                    emerald_bright,
                    tlf!(
                        "Total Records: {rows} • Table: {table}",
                        "rows" => &prof["total_rows"],
                        "table" => &prof["table"]
                    ),
                );

                egui::ScrollArea::both().show(ui, |ui| {
                    egui::Grid::new("profiler_grid")
                        .striped(true)
                        .spacing(Vec2::new(16.0, 6.0))
                        .show(ui, |ui| {
                            ui.strong(tl!("Column"));
                            ui.strong(tl!("Type"));
                            ui.strong(tl!("Nulls"));
                            ui.strong(tl!("Distinct Values"));
                            ui.strong(tl!("Min Bound"));
                            ui.strong(tl!("Max Bound"));
                            ui.end_row();

                            if let Some(cols) = prof["columns"].as_array() {
                                for col in cols {
                                    ui.colored_label(
                                        emerald_bright,
                                        col["name"].as_str().unwrap_or(""),
                                    );
                                    ui.colored_label(
                                        muted_gray,
                                        col["data_type"].as_str().unwrap_or(""),
                                    );
                                    let nulls = col["null_count"].as_u64().unwrap_or(0);
                                    if nulls > 0 {
                                        ui.colored_label(amber, format!("{nulls}"));
                                    } else {
                                        ui.label("0");
                                    }
                                    ui.colored_label(
                                        sky_blue,
                                        format!("{}", col["distinct_count"]),
                                    );
                                    ui.label(col["min_value"].as_str().unwrap_or("-"));
                                    ui.label(col["max_value"].as_str().unwrap_or("-"));
                                    ui.end_row();
                                }
                            }
                        });
                });
            }
        }
    }

    pub(crate) fn view_doctor(&mut self, ui: &mut egui::Ui) {
        let emerald_bright = Color32::from_rgb(52, 211, 153);
        let sky_blue = Color32::from_rgb(56, 189, 248);
        let amber = Color32::from_rgb(245, 158, 11);
        ui.horizontal(|ui| {
            ui.heading(tl!(
                "Database Health Inspector, Integrity Doctor & Repair Suite"
            ));
            ui.separator();
            if ui.button(tl!("🩺 Run Full Diagnostic Scan")).clicked() {
                self.run_diagnostics();
            }
        });
        ui.separator();

        let mut action_to_run = None;

        if let Some(ref res) = self.diagnostic_report {
            if res["success"] == true {
                let rep = &res["report"];
                let status = rep["status"].as_str().unwrap_or("HEALTHY");
                let is_healthy = rep["is_healthy"].as_bool().unwrap_or(false);
                let integrity_ok = rep["integrity_ok"].as_bool().unwrap_or(false);
                let fks = rep["fk_violations"].as_array();
                let fk_count = fks.map(|a| a.len()).unwrap_or(0);

                let (status_color, status_icon, status_desc) = match status {
                            "CORRUPTED" => (
                                Color32::from_rgb(239, 68, 68),
                                "🚨",
                                tl!("CRITICAL: B-Tree page corruption or invalid cell pointers detected! Immediate reindex or salvage required."),
                            ),
                            "DEGRADED" => (
                                amber,
                                "⚠️",
                                tl!("DEGRADED: Relational inconsistency detected. Orphan child rows violate foreign-key constraints."),
                            ),
                            _ => (
                                emerald_bright,
                                "✅",
                                tl!("HEALTHY: All SQLite B-Tree pages, indexes, and foreign-key constraints verified 100% consistent."),
                            ),
                        };

                // Health Status Card
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.heading(tlf!("{icon} Database Status:", "icon" => status_icon));
                        ui.colored_label(
                            status_color,
                            egui::RichText::new(format!("[{status}]"))
                                .size(20.0)
                                .strong(),
                        );
                    });
                    ui.colored_label(status_color, status_desc);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(tlf!(
                            "B-Tree Integrity: {result}",
                            "result" => if integrity_ok { tl!("PASS (ok)") } else { tl!("FAIL") }
                        ));
                        ui.separator();
                        ui.label(
                            tlf!("Foreign Key Violations: {count} orphans", "count" => fk_count),
                        );
                        ui.separator();
                        ui.label(
                            tlf!("Inspected Tables: {count}", "count" => &rep["total_tables"]),
                        );
                    });
                });

                ui.add_space(6.0);

                // If issues found, show details
                if !is_healthy {
                    ui.strong(tl!("Detected Anomalies & Inconsistencies:"));
                    if let Some(errs) = rep["integrity_errors"].as_array() {
                        for err in errs {
                            ui.colored_label(
                                Color32::from_rgb(239, 68, 68),
                                tlf!("• [B-Tree Corruption] {error}", "error" => err.as_str().unwrap_or("")),
                            );
                        }
                    }
                    if let Some(violations) = fks {
                        for v in violations {
                            ui.colored_label(amber, tlf!(
                                        "• [FK Orphan Violation] Table '{table}' rowid {rowid} -> non-existent row in '{target}' (constraint fkid {fkid})",
                                        "table" => v["table"].as_str().unwrap_or(""),
                                        "rowid" => &v["rowid"],
                                        "target" => v["target_table"].as_str().unwrap_or(""),
                                        "fkid" => &v["fkid"]
                                    ));
                        }
                    }
                    ui.separator();
                }

                // Automated Repair Action Center
                ui.heading(tl!("Automated Repair & Salvage Center"));
                ui.horizontal_wrapped(|ui| {
                            egui::Frame::group(ui.style()).show(ui, |ui| {
                                ui.set_min_width(260.0);
                                ui.colored_label(emerald_bright, tl!("⚡ Auto-Repair Sequence"));
                                ui.weak(tl!("Runs Reindex + Purge FK Orphans + Vacuum defrag in safe sequence."));
                                ui.add_space(4.0);
                                if ui.button(tl!("🔧 Execute Auto-Repair")).clicked() {
                                    action_to_run = Some("auto");
                                }
                            });

                            egui::Frame::group(ui.style()).show(ui, |ui| {
                                ui.set_min_width(260.0);
                                ui.colored_label(sky_blue, tl!("🔨 Rebuild B-Tree Indexes"));
                                ui.weak(tl!("Rebuilds all database indexes from table data without modifying rows."));
                                ui.add_space(4.0);
                                if ui.button(tl!("🔨 Execute REINDEX")).clicked() {
                                    action_to_run = Some("reindex");
                                }
                            });

                            egui::Frame::group(ui.style()).show(ui, |ui| {
                                ui.set_min_width(260.0);
                                ui.colored_label(amber, tl!("🧹 Purge Orphaned FK Rows"));
                                ui.weak(tl!("Deletes orphaned child records that violate foreign key integrity."));
                                ui.add_space(4.0);
                                if ui.button(tl!("🧹 Purge FK Orphans")).clicked() {
                                    action_to_run = Some("purge_orphans");
                                }
                            });

                            egui::Frame::group(ui.style()).show(ui, |ui| {
                                ui.set_min_width(260.0);
                                ui.colored_label(Color32::from_rgb(244, 63, 94), tl!("🛡️ Salvage & Clean Clone"));
                                ui.weak(tl!("Recovers surviving schemas and rows row-by-row into a brand new clean file."));
                                ui.add_space(2.0);
                                ui.horizontal(|ui| {
                                    ui.label(tl!("Path:"));
                                    ui.text_edit_singleline(&mut self.salvage_path);
                                });
                                if ui.button(tl!("🛡️ Salvage to Clean Clone")).clicked() {
                                    action_to_run = Some("salvage");
                                }
                            });
                        });

                // Show last repair output
                if let Some(ref rep_res) = self.repair_report {
                    ui.separator();
                    ui.strong(tl!("Last Repair Execution Log:"));
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.monospace(serde_json::to_string_pretty(rep_res).unwrap_or_default());
                    });
                }
            }
        } else {
            ui.label(tl!("Click 'Run Full Diagnostic Scan' above to inspect database B-tree pages and relational integrity."));
        }

        if let Some(act) = action_to_run {
            self.run_repair(act);
        }
    }
}
