//! Doctor view: check the open database for damage and repair it.
//!
//! Checking only reads. Each repair says what it does to the data; the two
//! that delete rows ask first.

use super::*;

/// What a repair does to the data in this file.
#[derive(Clone, Copy)]
enum Effect {
    NoDataChange,
    DeletesRows,
    NewFile,
}

impl Effect {
    fn badge(self, palette: &skins::SkinPalette) -> (Color32, String) {
        match self {
            Effect::NoDataChange => (palette.accent_ok, tl!("Changes no data")),
            Effect::DeletesRows => (palette.accent_b, tl!("Deletes rows")),
            Effect::NewFile => (
                palette.accent_a,
                tl!("Writes a new file; this one stays unchanged"),
            ),
        }
    }
}

impl DatabaseCraftGui {
    pub(crate) fn view_doctor(&mut self, ui: &mut egui::Ui) {
        let palette = self.skin.palette();
        ui.heading(tl!("Doctor"));
        ui.label(tl!(
            "Checks the open database for damage and for rows that point to records that no longer exist, and repairs what it finds."
        ));
        ui.add_space(4.0);
        if ui.button(tl!("Check database")).clicked() {
            self.run_diagnostics();
        }
        ui.separator();

        let Some(res) = self.diagnostic_report.clone() else {
            ui.label(tl!(
                "Nothing checked yet. Checking only reads the file and changes nothing."
            ));
            return;
        };
        if res["success"] != true {
            ui.colored_label(
                palette.accent_b,
                tlf!("The check failed: {error}", "error" => res["error"].as_str().unwrap_or("?")),
            );
            return;
        }

        let rep = &res["report"];
        let file_ok = rep["integrity_ok"].as_bool().unwrap_or(false);
        let broken = rep["fk_violations"].as_array().cloned().unwrap_or_default();
        let tables = rep["total_tables"].as_u64().unwrap_or(0);
        self.doctor_result(ui, &palette, rep, file_ok, &broken, tables);

        ui.add_space(8.0);
        ui.heading(tl!("Repairs"));
        let mut chosen: Option<&'static str> = None;
        ui.horizontal_wrapped(|ui| {
            let card = |ui: &mut egui::Ui, title: String, what: String, effect: Effect, enabled: bool| {
                let mut clicked = false;
                skins::skin_card(ui, &palette, |ui| ui.vertical(|ui| {
                    ui.set_width(250.0);
                    ui.strong(&title);
                    ui.label(what);
                    let (color, text) = effect.badge(&palette);
                    ui.colored_label(color, text);
                    ui.add_space(2.0);
                    clicked = ui.add_enabled(enabled, egui::Button::new(title)).clicked();
                }));
                clicked
            };
            if card(
                ui,
                tl!("Rebuild indexes"),
                tl!("Rebuilds the lookup indexes from the table data. Fixes wrong or slow searches after file damage."),
                Effect::NoDataChange,
                true,
            ) {
                chosen = Some("reindex");
            }
            if card(
                ui,
                tl!("Delete broken rows"),
                tln!(
                    "Deletes the {n} row that points to a missing record.",
                    "Deletes the {n} rows that point to missing records.",
                    broken.len()
                ),
                Effect::DeletesRows,
                !broken.is_empty(),
            ) {
                chosen = Some("purge_orphans");
            }
            if card(
                ui,
                tl!("Repair all"),
                tl!("Rebuilds indexes, deletes broken rows, then compacts the file."),
                Effect::DeletesRows,
                true,
            ) {
                chosen = Some("auto");
            }
            ui.end_row();
            skins::skin_card(ui, &palette, |ui| ui.vertical(|ui| {
                ui.set_width(520.0);
                let title = tl!("Salvage to a new file");
                ui.strong(&title);
                ui.label(tl!(
                    "Copies every table and row that can still be read into a new file. Use it when the file is damaged."
                ));
                let (color, text) = Effect::NewFile.badge(&palette);
                ui.colored_label(color, text);
                ui.horizontal(|ui| {
                    ui.label(tl!("New file:"));
                    ui.text_edit_singleline(&mut self.salvage_path);
                });
                if ui.button(title).clicked() {
                    chosen = Some("salvage");
                }
            }));
        });

        match chosen {
            Some(act @ ("purge_orphans" | "auto")) => self.doctor_confirm = Some(act),
            Some(act) => self.run_repair(act),
            None => {}
        }
        self.doctor_confirm_dialog(ui, &palette, broken.len());
        self.doctor_last_repair(ui, &palette);
    }

    /// The result of the last check, in plain words.
    fn doctor_result(
        &self,
        ui: &mut egui::Ui,
        palette: &skins::SkinPalette,
        rep: &Value,
        file_ok: bool,
        broken: &[Value],
        tables: u64,
    ) {
        skins::skin_card(ui, palette, |ui| {
            let (color, headline) = if !file_ok {
                (palette.accent_b, tl!("🚨 The database file is damaged."))
            } else if !broken.is_empty() {
                (
                    palette.accent_warn,
                    tln!(
                        "⚠️ {n} row points to a record that no longer exists.",
                        "⚠️ {n} rows point to records that no longer exist.",
                        broken.len()
                    ),
                )
            } else {
                (palette.accent_ok, tl!("✅ No problems found."))
            };
            ui.horizontal(|ui| {
                skins::status_led(ui, color);
                ui.colored_label(color, egui::RichText::new(headline).size(18.0).strong());
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(if file_ok {
                    tl!("File structure: intact")
                } else {
                    tl!("File structure: damaged")
                });
                ui.separator();
                ui.label(tln!("{n} broken row", "{n} broken rows", broken.len()));
                ui.separator();
                ui.label(tln!("{n} table checked", "{n} tables checked", tables));
            });
            if !file_ok {
                ui.label(tl!(
                    "Save a copy of the file before repairing. Salvage below copies what can still be read into a new file."
                ));
            }
        });

        if let Some(errs) = rep["integrity_errors"].as_array() {
            for err in errs {
                ui.colored_label(
                    palette.accent_b,
                    tlf!("• File damage: {error}", "error" => err.as_str().unwrap_or("")),
                );
            }
        }
        for v in broken.iter().take(50) {
            ui.colored_label(
                palette.accent_warn,
                tlf!(
                    "• Row {rowid} in '{table}' points to a missing row in '{target}'",
                    "rowid" => &v["rowid"],
                    "table" => v["table"].as_str().unwrap_or(""),
                    "target" => v["target_table"].as_str().unwrap_or("")
                ),
            );
        }
        if broken.len() > 50 {
            ui.weak(tln!(
                "... and {n} more",
                "... and {n} more",
                broken.len() - 50
            ));
        }
    }

    /// Ask before a repair that deletes rows.
    fn doctor_confirm_dialog(
        &mut self,
        ui: &mut egui::Ui,
        palette: &skins::SkinPalette,
        broken: usize,
    ) {
        let Some(act) = self.doctor_confirm else {
            return;
        };
        let mut run = false;
        let modal = egui::Modal::new(egui::Id::unique("doctor_confirm")).show(ui.ctx(), |ui| {
            ui.set_width(380.0);
            ui.heading(tl!("Delete rows?"));
            ui.label(tln!(
                "This deletes {n} row from the database. It cannot be undone.",
                "This deletes {n} rows from the database. It cannot be undone.",
                broken
            ));
            ui.label(tl!(
                "If you may need them, save a copy first (File > Save Copy As)."
            ));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui
                    .button(egui::RichText::new(tl!("Delete rows")).color(palette.accent_b))
                    .clicked()
                {
                    run = true;
                    ui.close();
                }
                if ui.button(tl!("Cancel")).clicked() {
                    ui.close();
                }
            });
        });
        if run {
            self.doctor_confirm = None;
            self.run_repair(act);
        } else if modal.should_close() {
            self.doctor_confirm = None;
        }
    }

    /// What the last repair did, in plain words; raw output under Details.
    fn doctor_last_repair(&self, ui: &mut egui::Ui, palette: &skins::SkinPalette) {
        let Some(res) = &self.repair_report else {
            return;
        };
        ui.separator();
        ui.strong(tl!("Last repair"));
        if res["success"] != true {
            ui.colored_label(
                palette.accent_b,
                tlf!("The repair failed: {error}", "error" => res["error"].as_str().unwrap_or("?")),
            );
        } else {
            let report = res.get("report").unwrap_or(res);
            if report["indexes_rebuilt"] == true || res["action"] == "reindex" {
                ui.label(tl!("• Indexes rebuilt"));
            }
            if let Some(n) = report["orphans_purged"].as_u64() {
                ui.label(tln!(
                    "• {n} broken row deleted",
                    "• {n} broken rows deleted",
                    n
                ));
            }
            if report["vacuum_succeeded"] == true {
                ui.label(tl!("• File compacted"));
            }
            if let Some(p) = report["salvage_path"].as_str() {
                ui.label(tlf!("• Readable data copied to {path}", "path" => p));
            }
            for loss in report["losses"].as_array().into_iter().flatten() {
                ui.colored_label(
                    palette.accent_b,
                    format!("• {}", said(loss.as_str().unwrap_or("?"))),
                );
            }
        }
        egui::CollapsingHeader::new(tl!("Details"))
            .id_salt("doctor_repair_details")
            .show(ui, |ui| {
                ui.monospace(serde_json::to_string_pretty(res).unwrap_or_default());
            });
    }
}
