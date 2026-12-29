//! Settings view (Edit > Preferences, Ctrl+,): skin, local model, canvas
//! defaults and the operating fences that are always on.

use super::*;

impl DatabaseCraftGui {
    pub(crate) fn view_settings(&mut self, ui: &mut egui::Ui) {
        let palette = self.skin.palette();
        let err = palette.accent_b;
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.heading(tl!("Settings"));
            ui.label(
                egui::RichText::new(tl!(
                    "Skin, local model, canvas defaults. Language and layout are in the View menu."
                ))
                .color(palette.text_secondary),
            );
            ui.add_space(8.0);

            self.skin_settings(ui);
            ui.add_space(12.0);

            skins::skin_card(ui, &palette, |ui| {
                ui.strong(tl!("Local model (Ollama, this machine)"));
                egui::Grid::new("settings_model")
                    .num_columns(2)
                    .spacing([12.0, 6.0])
                    .show(ui, |ui| {
                        ui.label(tl!("Base URL"));
                        if ui
                            .text_edit_singleline(&mut self.chat.cfg.base_url)
                            .changed()
                        {
                            self.llm_status = None;
                        }
                        ui.end_row();

                        ui.label(tl!("Model"));
                        ui.horizontal(|ui| {
                            let none = tl!("none selected");
                            ui.label(self.chat.cfg.model.clone().unwrap_or(none));
                            if ui.button(tl!("Refresh")).clicked() {
                                self.chat.refresh_models();
                                self.llm_status = None;
                            }
                        });
                        ui.end_row();

                        ui.label(tl!("Engine"));
                        ui.horizontal(|ui| {
                            for (label, engine) in [
                                (tl!("automatic"), databasecraft_core::llm::NlqEngine::Auto),
                                (tl!("local model"), databasecraft_core::llm::NlqEngine::Llm),
                                (tl!("keywords"), databasecraft_core::llm::NlqEngine::Keyword),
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
                        ui.end_row();
                    });
                if let Some(ref e) = self.chat.discover_error {
                    ui.colored_label(err, said(e));
                }
                if !self.chat.models.is_empty() {
                    egui::ScrollArea::vertical()
                        .id_salt("settings_models")
                        .max_height(120.0)
                        .show(ui, |ui| {
                            let mut picked: Option<String> = None;
                            for model in &self.chat.models {
                                let selected =
                                    self.chat.cfg.model.as_deref() == Some(model.as_str());
                                if ui.selectable_label(selected, model).clicked() {
                                    picked = Some(model.clone());
                                }
                            }
                            if let Some(model) = picked {
                                self.chat.cfg.model = Some(model);
                                self.llm_status = None;
                            }
                        });
                }
                ui.horizontal(|ui| {
                    if ui.button(tl!("Save model settings")).clicked() {
                        match databasecraft_core::llm::save_config(&self.chat.cfg) {
                            Ok(()) => {
                                self.nlq_engine = self.chat.cfg.engine.as_str().to_string();
                                self.llm_model_label = self.chat.cfg.model.clone();
                                self.llm_label_refresh_at = 0.0;
                                self.llm_status =
                                    Some(tl!("Saved. Environment variables still win when set."));
                            }
                            Err(e) => {
                                self.llm_status = Some(tlf!("Save failed: {error}", "error" => e));
                            }
                        }
                    }
                    let mut transcripts = self.chat.transcripts_on;
                    ui.checkbox(&mut transcripts, tl!("Save chat transcripts"));
                    if transcripts != self.chat.transcripts_on {
                        self.chat.transcripts_on = transcripts;
                        chat_dock::save_transcripts_on(transcripts);
                    }
                });
                if let Some(ref status) = self.llm_status {
                    ui.label(egui::RichText::new(status).color(palette.text_secondary));
                }
            });
            ui.add_space(12.0);

            skins::skin_card(ui, &palette, |ui| {
                ui.strong(tl!("Relational canvas"));
                ui.horizontal(|ui| {
                    ui.label(tl!("Row density"));
                    for (density, label) in [
                        (CanvasDensity::Compact, tl!("Compact")),
                        (CanvasDensity::Standard, tl!("Standard")),
                        (CanvasDensity::Relaxed, tl!("Relaxed")),
                    ] {
                        if ui
                            .selectable_label(self.canvas_density == density, label)
                            .clicked()
                        {
                            self.canvas_density = density;
                        }
                    }
                });
                ui.checkbox(
                    &mut self.canvas_show_sql_drawer,
                    tl!("Show the live SQL drawer on the canvas"),
                );
            });
            ui.add_space(12.0);

            skins::skin_card(ui, &palette, |ui| {
                ui.strong(tl!("Operating fences (always on)"));
                for line in [
                    tl!("Table and column names: letters, digits and underscores only."),
                    tl!("Values are bound as query parameters, never pasted into SQL."),
                    tl!("Watchdog churn alert: more than 10 changes to a table in 60 seconds."),
                    tl!("Disk warning: less than 500 MB free."),
                    tl!("Writes from natural language need your confirmation."),
                ] {
                    ui.label(format!("- {line}"));
                }
            });
        });
    }
}
