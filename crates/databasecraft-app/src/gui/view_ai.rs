//! AI workflows and RAG views.

use super::*;

impl DatabaseCraftGui {
    pub(super) fn view_ai(&mut self, ui: &mut egui::Ui) {
        let emerald_bright = Color32::from_rgb(52, 211, 153);
        let sky_blue = Color32::from_rgb(56, 189, 248);
        let amber = Color32::from_rgb(245, 158, 11);
        ui.heading("AI Copilot & Workflow Automation Engine");
        ui.separator();

        ui.horizontal(|ui| {
            if ui
                .selectable_label(self.ai_subtab == AiSubTab::Nlq, "💬 NL to SQL")
                .clicked()
            {
                self.ai_subtab = AiSubTab::Nlq;
            }
            if ui
                .selectable_label(self.ai_subtab == AiSubTab::Dedupe, "🔍 Fuzzy Dedupe")
                .clicked()
            {
                self.ai_subtab = AiSubTab::Dedupe;
            }
            if ui
                .selectable_label(self.ai_subtab == AiSubTab::Synthetic, "🧪 Synthetic Data")
                .clicked()
            {
                self.ai_subtab = AiSubTab::Synthetic;
            }
            if ui
                .selectable_label(self.ai_subtab == AiSubTab::Advisor, "🛡️ Schema Advisor")
                .clicked()
            {
                self.ai_subtab = AiSubTab::Advisor;
            }
            if ui
                .selectable_label(self.ai_subtab == AiSubTab::Ingest, "📄 Document Ingest")
                .clicked()
            {
                self.ai_subtab = AiSubTab::Ingest;
            }
        });
        ui.separator();

        match self.ai_subtab {
            AiSubTab::Nlq => {
                ui.label("Ask a question about the open database in plain language:");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.nlq_prompt).desired_width(500.0));
                    let busy = self.nlq_pending.is_some();
                    if ui
                        .add_enabled(!busy, egui::Button::new("⚡ Synthesize SQL"))
                        .clicked()
                    {
                        self.run_nlq();
                    }
                    self.nlq_engine_picker(ui);
                });
                ui.add_space(6.0);

                let mut run_exec = false;
                if let Some(res) = self.nlq_result.clone() {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        if res["success"] != true {
                            ui.colored_label(
                                Color32::from_rgb(185, 28, 28),
                                format!("Error: {}", res["error"].as_str().unwrap_or("unknown")),
                            );
                            return;
                        }
                        ui.strong("Generated SQL Statement:");
                        ui.monospace(res["sql"].as_str().unwrap_or(""));
                        ui.separator();
                        ui.label(format!(
                            "Explanation: {}",
                            res["explanation"].as_str().unwrap_or("")
                        ));
                        ui.label(format!(
                            "Target Table: {}",
                            res["target_table"].as_str().unwrap_or("")
                        ));
                        Self::nlq_engine_line(ui, &res);
                        let writes = res["read_only"] == false;
                        if writes {
                            ui.checkbox(
                                &mut self.nlq_write_confirmed,
                                "I have reviewed this statement and want it to change the data",
                            );
                        }
                        let can_run = !writes || self.nlq_write_confirmed;
                        if ui
                            .add_enabled(can_run, egui::Button::new("▶ Execute Generated Query"))
                            .clicked()
                        {
                            run_exec = true;
                        }
                    });
                }
                if run_exec {
                    self.active_tab = ActiveTab::Query;
                    self.execute_sql();
                }
            }
            AiSubTab::Dedupe => {
                ui.label("Detect near-duplicate records by word-overlap similarity (hashed word vectors, no language model):");
                ui.horizontal(|ui| {
                    ui.label(format!(
                        "Target Table: {}",
                        self.selected_table.as_deref().unwrap_or("None")
                    ));
                    ui.separator();
                    ui.label("Column:");
                    ui.text_edit_singleline(&mut self.dedupe_column);
                    ui.separator();
                    ui.label("Similarity Threshold:");
                    ui.add(egui::Slider::new(&mut self.dedupe_threshold, 0.5..=0.99).text("sim"));
                    if ui.button("🔍 Find Duplicates").clicked() {
                        self.run_dedupe();
                    }
                });
                ui.separator();

                if let Some(ref res) = self.dedupe_result {
                    if res["success"] == true {
                        ui.colored_label(
                            emerald_bright,
                            format!(
                                "Evaluated {} pairs • Found {} duplicate clusters",
                                res["pairs_evaluated"], res["duplicates_found"]
                            ),
                        );
                        egui::ScrollArea::both().show(ui, |ui| {
                            if let Some(clusters) = res["clusters"].as_array() {
                                for c in clusters {
                                    egui::Frame::group(ui.style()).show(ui, |ui| {
                                        let sim = c["similarity"].as_f64().unwrap_or(0.0);
                                        ui.horizontal(|ui| {
                                            ui.colored_label(
                                                amber,
                                                format!("{:.1}% Match", sim * 100.0),
                                            );
                                            ui.strong(format!(
                                                "Record #{} vs #{}",
                                                c["id_a"], c["id_b"]
                                            ));
                                        });
                                        ui.label(format!(
                                            "A: '{}'",
                                            c["text_a"].as_str().unwrap_or("")
                                        ));
                                        ui.label(format!(
                                            "B: '{}'",
                                            c["text_b"].as_str().unwrap_or("")
                                        ));
                                        ui.colored_label(
                                            sky_blue,
                                            c["recommendation"].as_str().unwrap_or(""),
                                        );
                                    });
                                    ui.add_space(4.0);
                                }
                            }
                        });
                    }
                }
            }
            AiSubTab::Synthetic => {
                ui.label(
                    "Generate realistic, context-aware synthetic rows with valid foreign keys:",
                );
                ui.horizontal(|ui| {
                    ui.label(format!(
                        "Target Table: {}",
                        self.selected_table.as_deref().unwrap_or("None")
                    ));
                    ui.separator();
                    ui.label("Row Count:");
                    ui.add(egui::Slider::new(&mut self.synthetic_count, 1..=50));
                    ui.checkbox(&mut self.synthetic_insert, "Insert directly into database");
                    if ui.button("🧪 Generate Rows").clicked() {
                        self.run_synthetic();
                    }
                });
                ui.separator();

                if let Some(ref res) = self.synthetic_result {
                    if res["success"] == true {
                        ui.colored_label(
                            emerald_bright,
                            format!(
                                "Generated {} records (inserted: {})",
                                res["requested_count"], res["inserted"]
                            ),
                        );
                        egui::ScrollArea::both().show(ui, |ui| {
                            ui.monospace(
                                serde_json::to_string_pretty(&res["records"]).unwrap_or_default(),
                            );
                        });
                    }
                }
            }
            AiSubTab::Advisor => {
                ui.horizontal(|ui| {
                            ui.label("Scan schema for missing indexes, primary keys, and performance bottlenecks:");
                            if ui.button("🛡️ Scan Schema").clicked() {
                                self.run_advisor();
                            }
                        });
                ui.separator();

                if let Some(ref res) = self.advisor_result {
                    if res["success"] == true {
                        ui.colored_label(
                            emerald_bright,
                            format!(
                                "Inspected {} tables • Found {} optimization recommendations",
                                res["total_tables"], res["issues_found"]
                            ),
                        );
                        egui::ScrollArea::both().show(ui, |ui| {
                            if let Some(recs) = res["recommendations"].as_array() {
                                for r in recs {
                                    egui::Frame::group(ui.style()).show(ui, |ui| {
                                        let priority = r["priority"].as_str().unwrap_or("INFO");
                                        let color = match priority {
                                            "HIGH" => Color32::from_rgb(239, 68, 68),
                                            "MEDIUM" => amber,
                                            _ => sky_blue,
                                        };
                                        ui.horizontal(|ui| {
                                            ui.colored_label(color, format!("[{priority}]"));
                                            ui.strong(format!(
                                                "Table '{}': {}",
                                                r["table"].as_str().unwrap_or(""),
                                                r["issue"].as_str().unwrap_or("")
                                            ));
                                        });
                                        ui.label(r["recommendation"].as_str().unwrap_or(""));
                                        if let Some(ddl) = r["ddl_fix"].as_str() {
                                            ui.monospace(format!("Fix DDL: {ddl}"));
                                        }
                                    });
                                    ui.add_space(4.0);
                                }
                            }
                        });
                    }
                }
            }
            AiSubTab::Ingest => {
                ui.label("Ingest unstructured text or notes with automatic section chunking and vector indexing:");
                ui.horizontal(|ui| {
                    ui.label("Title:");
                    ui.text_edit_singleline(&mut self.ingest_title);
                    ui.label("Tags (comma separated):");
                    ui.text_edit_singleline(&mut self.ingest_tags);
                    if ui.button("📄 Ingest & Chunk").clicked() {
                        self.run_ingest();
                    }
                });
                ui.label("Document Content (Markdown):");
                ui.add(
                    egui::TextEdit::multiline(&mut self.ingest_content)
                        .desired_rows(6)
                        .desired_width(f32::INFINITY),
                );

                if let Some(ref res) = self.ingest_result {
                    if res["success"] == true {
                        ui.colored_label(
                            emerald_bright,
                            format!(
                                "Successfully indexed {} chunks into tables: '{}', '{}', '{}'",
                                res["chunks_indexed"],
                                res["target_table"],
                                res["vector_table"],
                                res["fts_table"]
                            ),
                        );
                    }
                }
            }
        }
    }

    pub(super) fn view_rag(&mut self, ui: &mut egui::Ui) {
        let emerald_bright = Color32::from_rgb(52, 211, 153);
        ui.heading("RAG & In-Process Retrieval Workbench (BM25 + hashed word vectors)");
        ui.separator();

        ui.horizontal(|ui| {
            ui.label("Search Query:");
            ui.add(egui::TextEdit::singleline(&mut self.rag_text).desired_width(400.0));
            if ui.button("⚡ Search").clicked() {
                self.run_rag_search();
            }
        });

        ui.separator();
        if let Some(ref res) = self.rag_results {
            egui::ScrollArea::both().show(ui, |ui| {
                if let Some(hits) = res["hits"].as_array() {
                    ui.colored_label(
                        emerald_bright,
                        format!(
                            "Retrieved {} hits (retrieval mode: {}):",
                            hits.len(),
                            res["mode"].as_str().unwrap_or("hybrid")
                        ),
                    );
                    for (i, hit) in hits.iter().enumerate() {
                        egui::Frame::group(ui.style()).show(ui, |ui| {
                            let score = hit
                                .get("rrf_score")
                                .or_else(|| hit.get("score"))
                                .and_then(|v| v.as_f64())
                                .unwrap_or(0.0);
                            ui.horizontal(|ui| {
                                ui.strong(format!("#{}: ID {}", i + 1, hit["id"]));
                                ui.colored_label(
                                    emerald_bright,
                                    format!("Similarity Score: {:.4}", score),
                                );
                            });
                            if !hit["metadata"].is_null() {
                                ui.monospace(
                                    serde_json::to_string_pretty(&hit["metadata"])
                                        .unwrap_or_default(),
                                );
                            }
                        });
                        ui.add_space(4.0);
                    }
                } else {
                    ui.monospace(serde_json::to_string_pretty(res).unwrap_or_default());
                }
            });
        }
    }
}
