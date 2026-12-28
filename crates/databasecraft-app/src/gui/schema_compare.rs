//! Schema view: compare the open database's schema with another database.

use super::*;
use crate::connections::Target;

impl DatabaseCraftGui {
    /// Compare with `other` (a database file path or a postgres:// URL).
    pub fn compare_schema_with(&mut self, other: &str) {
        let res = self.runtime.block_on(dispatch(
            Command::SchemaDiff {
                other: other.to_string(),
            },
            &self.store,
        ));
        self.status_message = if res["success"] == true {
            tl!("Schema comparison finished")
        } else {
            tlf!("Schema comparison failed: {error}", "error" => res["error"].as_str().unwrap_or("?"))
        };
        self.schema_diff_result = Some(res);
    }

    fn pick_and_compare(&mut self) {
        let picked = rfd::FileDialog::new()
            .set_title(tl!("Compare with database file"))
            .add_filter(
                tl!("SQLite database"),
                &["sqlite", "sqlite3", "db", "db3", "dbcraft"],
            )
            .add_filter(tl!("All files"), &["*"])
            .pick_file();
        if let Some(path) = picked {
            self.compare_schema_with(&path.display().to_string());
        }
    }

    pub(crate) fn schema_compare_panel(&mut self, ui: &mut egui::Ui) {
        let mut compare: Option<String> = None;
        egui::CollapsingHeader::new(tl!("Compare with another database"))
            .id_salt("schema_compare")
            .default_open(self.schema_diff_result.is_some())
            .show(ui, |ui| {
                ui.label(tl!(
                    "Shows which tables, columns, foreign keys and indexes differ between this database and another one. The other database is only read."
                ));
                ui.horizontal_wrapped(|ui| {
                    if ui.button(tl!("Choose file...")).clicked() {
                        compare = Some(String::new());
                    }
                    let files: Vec<(String, String)> = self
                        .saved_connections
                        .iter()
                        .filter_map(|c| match &c.target {
                            Target::Sqlite { path } => Some((c.name.clone(), path.clone())),
                            Target::Server { .. } => None,
                        })
                        .collect();
                    if !files.is_empty() {
                        egui::ComboBox::from_id_salt("schema_compare_saved")
                            .selected_text(tl!("Saved connection..."))
                            .show_ui(ui, |ui| {
                                for (name, path) in &files {
                                    if ui.selectable_label(false, name).clicked() {
                                        compare = Some(path.clone());
                                    }
                                }
                            });
                    }
                    ui.label(tl!("or server URL:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.schema_diff_url)
                            .hint_text("postgres://user:password@host:5432/db")
                            .desired_width(260.0),
                    );
                    if ui
                        .add_enabled(
                            !self.schema_diff_url.trim().is_empty(),
                            egui::Button::new(tl!("Compare")),
                        )
                        .clicked()
                    {
                        compare = Some(self.schema_diff_url.trim().to_string());
                    }
                });
                if let Some(res) = &self.schema_diff_result {
                    ui.add_space(4.0);
                    show_diff(ui, res, &self.skin.palette());
                }
            });
        match compare {
            Some(s) if s.is_empty() => self.pick_and_compare(),
            Some(s) => self.compare_schema_with(&s),
            None => {}
        }
        ui.separator();
    }
}

/// The result in words: this database is "here", the other one "there".
fn show_diff(ui: &mut egui::Ui, res: &Value, palette: &skins::SkinPalette) {
    if res["success"] != true {
        ui.colored_label(
            palette.accent_b,
            tlf!("Could not compare: {error}", "error" => res["error"].as_str().unwrap_or("?")),
        );
        return;
    }
    let d = &res["diff"];
    let names = |v: &Value| -> Vec<String> {
        v.as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default()
    };
    ui.weak(tlf!("Compared with {other}", "other" => res["other"].as_str().unwrap_or("")));
    let same = d["tables_same"].as_u64().unwrap_or(0);
    if res["identical"] == true {
        ui.horizontal(|ui| {
            skins::status_led(ui, palette.accent_ok);
            ui.colored_label(
                palette.accent_ok,
                tln!(
                    "✅ Same schema: {n} table matches.",
                    "✅ Same schema: all {n} tables match.",
                    same
                ),
            );
        });
        return;
    }
    ui.label(tln!(
        "{n} table is the same.",
        "{n} tables are the same.",
        same
    ));
    let only_here = names(&d["tables_only_left"]);
    if !only_here.is_empty() {
        ui.colored_label(
            palette.accent_warn,
            tlf!("Tables only here: {tables}", "tables" => only_here.join(", ")),
        );
    }
    let only_there = names(&d["tables_only_right"]);
    if !only_there.is_empty() {
        ui.colored_label(
            palette.accent_warn,
            tlf!("Tables only there: {tables}", "tables" => only_there.join(", ")),
        );
    }
    for t in d["tables_changed"].as_array().into_iter().flatten() {
        let table = t["table"].as_str().unwrap_or("");
        egui::CollapsingHeader::new(tlf!("Table '{table}' differs", "table" => table))
            .id_salt(("schema_diff_table", table))
            .default_open(true)
            .show(ui, |ui| {
                let list = |ui: &mut egui::Ui, label: String, v: &Value| {
                    let items = names(v);
                    if !items.is_empty() {
                        ui.label(format!("{label} {}", items.join(", ")));
                    }
                };
                list(ui, tl!("Columns only here:"), &t["columns_only_left"]);
                list(ui, tl!("Columns only there:"), &t["columns_only_right"]);
                for c in t["columns_changed"].as_array().into_iter().flatten() {
                    ui.label(tlf!(
                        "Column {column}: here {left}, there {right}",
                        "column" => c["column"].as_str().unwrap_or(""),
                        "left" => c["left"].as_str().unwrap_or(""),
                        "right" => c["right"].as_str().unwrap_or("")
                    ));
                }
                list(
                    ui,
                    tl!("Foreign keys only here:"),
                    &t["foreign_keys_only_left"],
                );
                list(
                    ui,
                    tl!("Foreign keys only there:"),
                    &t["foreign_keys_only_right"],
                );
                list(ui, tl!("Indexes only here:"), &t["indexes_only_left"]);
                list(ui, tl!("Indexes only there:"), &t["indexes_only_right"]);
            });
    }
}
