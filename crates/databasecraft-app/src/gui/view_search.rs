//! Search view: full-text search over the database's existing tables.

use super::*;

const AMBER: Color32 = Color32::from_rgb(245, 158, 11);
const RED: Color32 = Color32::from_rgb(239, 68, 68);

impl DatabaseCraftGui {
    /// Search for `search_text` in the chosen table, or in every table.
    pub fn run_text_search(&mut self) {
        let res = self.runtime.block_on(dispatch(
            Command::TextSearch {
                query: self.search_text.clone(),
                table: self.search_table.clone(),
                limit: None,
                offset: None,
            },
            &self.store,
        ));
        self.status_message = if res["success"] == true {
            tlf!(
                "Search: {hits} hits in {tables} tables",
                "hits" => res["total_hits"],
                "tables" => res["results"].as_array().map_or(0, |a| a.len())
            )
        } else {
            tlf!("Search failed: {error}", "error" => res["error"].as_str().unwrap_or("?"))
        };
        self.search_result = Some(res);
    }

    /// Build (or with `drop`, remove) the search index of `table`, then search again.
    pub fn set_search_index(&mut self, table: &str, drop: bool) {
        let res = self.runtime.block_on(dispatch(
            Command::TextIndex {
                table: table.to_string(),
                columns: None,
                drop,
            },
            &self.store,
        ));
        // Search again first, so the index message is the one left in the status bar.
        if !self.search_text.trim().is_empty() {
            self.run_text_search();
        }
        self.status_message = match (res["success"] == true, drop) {
            (true, false) => tlf!(
                "Indexed {table} for search ({rows} rows)",
                "table" => table,
                "rows" => res["rows_indexed"]
            ),
            (true, true) => tlf!("Removed the search index of {table}", "table" => table),
            (false, _) => tlf!(
                "Could not change the search index: {error}",
                "error" => res["error"].as_str().unwrap_or("?")
            ),
        };
    }

    pub(crate) fn view_search(&mut self, ui: &mut egui::Ui) {
        ui.heading(tl!("Search Tables"));
        ui.label(tl!(
            "Finds rows in the open database that contain every word you type, in any text column. A word ending in * matches its start (inv* finds invoice). Tables with a search index answer faster, ranked, and ignore accents."
        ));
        ui.add_space(4.0);
        let mut go = false;
        ui.horizontal(|ui| {
            let edit = ui.add(
                egui::TextEdit::singleline(&mut self.search_text)
                    .hint_text(tl!("Words to find"))
                    .desired_width(320.0),
            );
            if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                go = true;
            }
            let all = tl!("All tables");
            egui::ComboBox::from_id_salt("search_table")
                .selected_text(self.search_table.clone().unwrap_or_else(|| all.clone()))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.search_table, None, all);
                    for t in &self.tables {
                        ui.selectable_value(&mut self.search_table, Some(t.clone()), t);
                    }
                });
            if ui
                .add_enabled(
                    !self.search_text.trim().is_empty(),
                    egui::Button::new(tl!("Search")),
                )
                .clicked()
            {
                go = true;
            }
        });
        if go && !self.search_text.trim().is_empty() {
            self.run_text_search();
        }
        ui.separator();

        let mut index_action: Option<(String, bool)> = None;
        let sqlite = self.store.dialect() == databasecraft_store::SqlDialect::Sqlite;
        egui::ScrollArea::vertical().show(ui, |ui| {
            let Some(res) = &self.search_result else {
                return;
            };
            if res["success"] != true {
                ui.colored_label(
                    RED,
                    tlf!("Search failed: {error}", "error" => res["error"].as_str().unwrap_or("?")),
                );
                return;
            }
            let groups = res["results"].as_array().cloned().unwrap_or_default();
            if groups.is_empty() {
                ui.label(tlf!(
                    "Nothing found for \"{query}\" in {n} tables.",
                    "query" => res["query"].as_str().unwrap_or(""),
                    "n" => res["tables_searched"]
                ));
                return;
            }
            for g in &groups {
                let table = g["table"].as_str().unwrap_or("").to_string();
                let hits = g["hits"].as_array().cloned().unwrap_or_default();
                let indexed = g["method"] == "index";
                ui.horizontal(|ui| {
                    ui.strong(&table);
                    let more = if g["has_more"] == true { "+" } else { "" };
                    ui.label(format!("{}{more}", tln!("{n} hit", "{n} hits", hits.len())));
                    if indexed {
                        ui.weak(tl!("(search index)"));
                        if ui.small_button(tl!("Remove index")).clicked() {
                            index_action = Some((table.clone(), true));
                        }
                    } else if sqlite {
                        ui.colored_label(AMBER, tl!("(scanned)"));
                        if ui.small_button(tl!("Index for faster search")).clicked() {
                            index_action = Some((table.clone(), false));
                        }
                    }
                });
                for h in &hits {
                    let snippet = h["snippet"].as_str().unwrap_or("");
                    let summary: Vec<String> = h["row"]
                        .as_object()
                        .map(|o| {
                            o.iter()
                                .take(4)
                                .map(|(k, v)| match v {
                                    Value::String(s) => format!("{k}: {s}"),
                                    other => format!("{k}: {other}"),
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    ui.indent(("search_hit", &table), |ui| {
                        if !snippet.is_empty() {
                            ui.label(snippet);
                        }
                        ui.weak(summary.join("  ·  "));
                    });
                }
                ui.add_space(6.0);
            }
        });
        if let Some((table, drop)) = index_action {
            self.set_search_index(&table, drop);
        }
    }
}
