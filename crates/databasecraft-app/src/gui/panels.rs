//! RAG, export, watchdog, demo data, and the side panels and dialogs the shell hosts.

use super::*;

impl DatabaseCraftGui {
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
                self.status_message = tl!("No table selected for export");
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
        self.status_message =
            tlf!("Export generated for {target}", "target" => format!("{:?}", self.export_target));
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
        let emitted = res["new_alerts_emitted"].as_u64().unwrap_or(0);
        let health = said(super::view_alerts::health_of(&res));
        self.status_message = tlf!(
            "Watchdog scan complete in {ms} ms: {emitted} notifications emitted (Health: {health})",
            "ms" => elapsed,
            "emitted" => emitted,
            "health" => health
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
        self.status_message = tlf!("Acknowledged notification {id}", "id" => id);
    }

    /// Fill the database with one of the bundled demo datasets and open it.
    pub fn seed_preset(&mut self, name: &str) {
        let _ = self.runtime.block_on(dispatch(
            Command::SeedDemo {
                name: name.to_string(),
            },
            &self.store,
        ));
        self.refresh_tables();
        if name == "northwind" && self.tables.iter().any(|t| t == "customers") {
            self.selected_table = Some("customers".to_string());
            self.load_table_data("customers");
            self.init_canvas_for_table("customers");
            self.sprout_relation("orders", true);
            self.active_tab = ActiveTab::Canvas;
        } else if let Some(t) = self.tables.first().cloned() {
            self.selected_table = Some(t.clone());
            self.load_table_data(&t);
            self.init_canvas_for_table(&t);
        }
        self.status_message = tlf!("Seeded demo dataset {name}", "name" => name);
    }

    /// Saved perspectives as chips above the canvas.
    pub(crate) fn perspective_strip(&mut self, ui: &mut egui::Ui) {
        let mut load_persp: Option<String> = None;
        let mut del_persp: Option<String> = None;
        let palette = CanvasPalette::from_skin(&self.skin.palette());
        ui.horizontal_wrapped(|ui| {
            let active_perspective = self
                .active_perspective_name
                .as_deref()
                .or(self.canvas_root_table.as_deref())
                .or(self.selected_table.as_deref())
                .map(str::to_string)
                .unwrap_or_else(|| tl!("Perspective"));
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
                        egui::RichText::new(pname).color(if is_active {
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
                    .on_hover_text(tlf!("Delete saved perspective '{name}'", "name" => pname))
                    .clicked()
                {
                    del_persp = Some(pname.clone());
                }
            }
            if ui
                .small_button("+")
                .on_hover_text(tl!("Open SQL & NLQ Console"))
                .clicked()
            {
                self.active_tab = ActiveTab::Query;
            }

            ui.separator();
        });
        if let Some(name) = load_persp {
            self.load_saved_perspective(&name);
        }
        if let Some(name) = del_persp {
            self.delete_saved_perspective(&name);
        }
    }

    /// The database's tables, filterable; a click opens the table on the canvas.
    pub(crate) fn data_sources(&mut self, ui: &mut egui::Ui) {
        let palette = CanvasPalette::from_skin(&self.skin.palette());
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.strong(tlf!("DATA SOURCES ({count})", "count" => self.tables.len()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .small_button("↻")
                    .on_hover_text(tl!("Refresh tables"))
                    .clicked()
                {
                    self.refresh_tables();
                }
            });
        });
        ui.add_space(2.0);

        ui.add(
            egui::TextEdit::singleline(&mut self.table_search).hint_text(tl!("Filter tables...")),
        );
        let search_lower = self.table_search.trim().to_lowercase();
        ui.add_space(4.0);

        let mut table_to_select = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for t in &self.tables {
                    if !search_lower.is_empty() && !t.to_lowercase().contains(&search_lower) {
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
    }

    /// Right-hand chat dock (Window > Chat, Ctrl+J).
    pub(crate) fn chat_dock(&mut self, ui: &mut egui::Ui) {
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        self.chat.poll(&today);
        let palette = self.skin.palette();
        match self.chat.show(ui, &palette) {
            chat_dock::DockAction::None => {}
            chat_dock::DockAction::Send => {
                let rt = self.runtime.clone();
                let store = self.store.clone();
                if self.chat.send(&rt, &store, &today) {
                    self.active_tab = ActiveTab::Settings;
                }
            }
            chat_dock::DockAction::OpenSettings => {
                self.active_tab = ActiveTab::Settings;
            }
        }
        if self.chat.sending {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(150));
        }
    }

    /// File > Import CSV / JSON... dialog.
    pub(crate) fn import_dialog(&mut self, ctx: &egui::Context) {
        if self.import_dialog_open {
            let mut open = true;
            egui::Window::new(tl!("Import CSV / JSON Dataset"))
                .id(egui::Id::unique("import_dataset_window"))
                .open(&mut open)
                .default_width(420.0)
                .show(ctx, |ui| {
                    ui.label(tl!("Import a local .csv or .json (array of objects) file into a new SQLite table:"));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(tl!("File Path:"));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.import_file_path)
                                .hint_text("C:\\path\\to\\data.csv")
                                .desired_width(290.0),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label(tl!("Table Name:"));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.import_table_name)
                                .desired_width(200.0),
                        );
                    });
                    if let Some(ref st) = self.import_status {
                        ui.add_space(4.0);
                        ui.colored_label(self.skin.palette().accent_a, st);
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button(tl!("Import")).clicked() {
                            let p = self.import_file_path.clone();
                            let t = self.import_table_name.clone();
                            self.import_local_file(&p, &t);
                        }
                        if ui.button(tl!("Close")).clicked() {
                            self.import_dialog_open = false;
                        }
                    });
                });
            if !open {
                self.import_dialog_open = false;
            }
        }
    }
}
