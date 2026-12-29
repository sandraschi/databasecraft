//! AI workflows and RAG views.

use super::*;

impl DatabaseCraftGui {
    pub(crate) fn view_ai(&mut self, ui: &mut egui::Ui) {
        let palette = self.skin.palette();
        let emerald_bright = palette.accent_ok;
        let sky_blue = palette.accent_a;
        let amber = palette.accent_warn;
        let err_col = palette.accent_b;
        ui.heading(tl!("AI Copilot & Workflow Automation Engine"));
        ui.separator();

        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(self.ai_subtab == AiSubTab::Nlq, tl!("💬 NL to SQL"))
                .clicked()
            {
                self.ai_subtab = AiSubTab::Nlq;
            }
            if ui
                .selectable_label(self.ai_subtab == AiSubTab::Dedupe, tl!("🔍 Fuzzy Dedupe"))
                .clicked()
            {
                self.ai_subtab = AiSubTab::Dedupe;
            }
            if ui
                .selectable_label(
                    self.ai_subtab == AiSubTab::Synthetic,
                    tl!("🧪 Synthetic Data"),
                )
                .clicked()
            {
                self.ai_subtab = AiSubTab::Synthetic;
            }
            if ui
                .selectable_label(
                    self.ai_subtab == AiSubTab::Advisor,
                    tl!("🛡️ Schema Advisor"),
                )
                .clicked()
            {
                self.ai_subtab = AiSubTab::Advisor;
            }
            if ui
                .selectable_label(
                    self.ai_subtab == AiSubTab::Ingest,
                    tl!("📄 Document Ingest"),
                )
                .clicked()
            {
                self.ai_subtab = AiSubTab::Ingest;
            }
        });
        ui.separator();

        match self.ai_subtab {
            AiSubTab::Nlq => {
                ui.label(tl!(
                    "Ask a question about the open database in plain language:"
                ));
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.nlq_prompt).desired_width(500.0));
                    let busy = self.nlq_pending.is_some();
                    if ui
                        .add_enabled(!busy, egui::Button::new(tl!("⚡ Synthesize SQL")))
                        .clicked()
                    {
                        self.run_nlq();
                    }
                    self.nlq_engine_picker(ui);
                });
                ui.add_space(6.0);

                let mut run_exec = false;
                if let Some(res) = self.nlq_result.clone() {
                    skins::skin_card(ui, &palette, |ui| {
                        if res["success"] != true {
                            let err = res["error"]
                                .as_str()
                                .map(str::to_string)
                                .unwrap_or_else(|| tl!("unknown"));
                            ui.colored_label(err_col, tlf!("Error: {error}", "error" => err));
                            return;
                        }
                        ui.strong(tl!("Generated SQL Statement:"));
                        ui.monospace(res["sql"].as_str().unwrap_or(""));
                        ui.separator();
                        ui.label(tlf!(
                            "Explanation: {explanation}",
                            "explanation" => res["explanation"].as_str().unwrap_or("")
                        ));
                        ui.label(tlf!(
                            "Target Table: {table}",
                            "table" => res["target_table"].as_str().unwrap_or("")
                        ));
                        Self::nlq_engine_line(ui, &res, &palette);
                        let writes = res["read_only"] == false;
                        if writes {
                            ui.checkbox(
                                &mut self.nlq_write_confirmed,
                                tl!(
                                    "I have reviewed this statement and want it to change the data"
                                ),
                            );
                        }
                        let can_run = !writes || self.nlq_write_confirmed;
                        if ui
                            .add_enabled(
                                can_run,
                                egui::Button::new(tl!("▶ Execute Generated Query")),
                            )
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
                ui.label(tl!("Detect near-duplicate records by word-overlap similarity (hashed word vectors, no language model):"));
                ui.horizontal_wrapped(|ui| {
                    ui.label(tlf!(
                        "Target Table: {table}",
                        "table" => self.selected_table.clone().unwrap_or_else(|| tl!("None"))
                    ));
                    ui.separator();
                    ui.label(tl!("Column:"));
                    ui.text_edit_singleline(&mut self.dedupe_column);
                    ui.separator();
                    ui.label(tl!("Similarity Threshold:"));
                    ui.add(
                        egui::Slider::new(&mut self.dedupe_threshold, 0.5..=0.99).text(tl!("sim")),
                    );
                    if ui.button(tl!("🔍 Find Duplicates")).clicked() {
                        self.run_dedupe();
                    }
                });
                ui.separator();

                if let Some(ref res) = self.dedupe_result {
                    if res["success"] == true {
                        ui.colored_label(
                            emerald_bright,
                            tlf!(
                                "Evaluated {pairs} pairs • Found {clusters} duplicate clusters",
                                "pairs" => res["pairs_evaluated"],
                                "clusters" => res["duplicates_found"]
                            ),
                        );
                        egui::ScrollArea::both().show(ui, |ui| {
                            if let Some(clusters) = res["clusters"].as_array() {
                                for c in clusters {
                                    skins::skin_card(ui, &palette, |ui| {
                                        let sim = c["similarity"].as_f64().unwrap_or(0.0);
                                        ui.horizontal(|ui| {
                                            ui.colored_label(
                                                amber,
                                                tlf!(
                                                    "{pct}% Match",
                                                    "pct" => format!("{:.1}", sim * 100.0)
                                                ),
                                            );
                                            ui.strong(tlf!(
                                                "Record #{id_a} vs #{id_b}",
                                                "id_a" => c["id_a"],
                                                "id_b" => c["id_b"]
                                            ));
                                        });
                                        ui.label(tlf!(
                                            "A: '{text}'",
                                            "text" => c["text_a"].as_str().unwrap_or("")
                                        ));
                                        ui.label(tlf!(
                                            "B: '{text}'",
                                            "text" => c["text_b"].as_str().unwrap_or("")
                                        ));
                                        ui.colored_label(
                                            sky_blue,
                                            said(c["recommendation"].as_str().unwrap_or("")),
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
                ui.label(tl!(
                    "Generate realistic, context-aware synthetic rows with valid foreign keys:"
                ));
                ui.horizontal_wrapped(|ui| {
                    ui.label(tlf!(
                        "Target Table: {table}",
                        "table" => self.selected_table.clone().unwrap_or_else(|| tl!("None"))
                    ));
                    ui.separator();
                    ui.label(tl!("Row Count:"));
                    ui.add(egui::Slider::new(&mut self.synthetic_count, 1..=50));
                    ui.checkbox(
                        &mut self.synthetic_insert,
                        tl!("Insert directly into database"),
                    );
                    if ui.button(tl!("🧪 Generate Rows")).clicked() {
                        self.run_synthetic();
                    }
                });
                ui.separator();

                if let Some(ref res) = self.synthetic_result {
                    if res["success"] == true {
                        ui.colored_label(
                            emerald_bright,
                            tlf!(
                                "Generated {count} records (inserted: {inserted})",
                                "count" => res["requested_count"],
                                "inserted" => res["inserted"]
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
                ui.horizontal_wrapped(|ui| {
                    ui.label(tl!("Scan schema for missing indexes, primary keys, and performance bottlenecks:"));
                    if ui.button(tl!("🛡️ Scan Schema")).clicked() {
                        self.run_advisor();
                    }
                });
                ui.separator();

                if let Some(ref res) = self.advisor_result {
                    if res["success"] == true {
                        ui.colored_label(
                            emerald_bright,
                            tlf!(
                                "Inspected {tables} tables • Found {issues} optimization recommendations",
                                "tables" => res["total_tables"],
                                "issues" => res["issues_found"]
                            ),
                        );
                        egui::ScrollArea::both().show(ui, |ui| {
                            if let Some(recs) = res["recommendations"].as_array() {
                                for r in recs {
                                    skins::skin_card(ui, &palette, |ui| {
                                        let priority = r["priority"].as_str().unwrap_or("INFO");
                                        let color = match priority {
                                            "HIGH" => err_col,
                                            "MEDIUM" => amber,
                                            _ => sky_blue,
                                        };
                                        ui.horizontal(|ui| {
                                            ui.colored_label(
                                                color,
                                                format!("[{}]", said(priority)),
                                            );
                                            ui.strong(tlf!(
                                                "Table '{table}': {issue}",
                                                "table" => r["table"].as_str().unwrap_or(""),
                                                "issue" => r["issue"].as_str().unwrap_or("")
                                            ));
                                        });
                                        ui.label(said(r["recommendation"].as_str().unwrap_or("")));
                                        if let Some(ddl) = r["ddl_fix"].as_str() {
                                            ui.monospace(tlf!("Fix DDL: {ddl}", "ddl" => ddl));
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
                ui.label(tl!("Ingest unstructured text or notes with automatic section chunking and vector indexing:"));
                ui.horizontal_wrapped(|ui| {
                    ui.label(tl!("Title:"));
                    ui.text_edit_singleline(&mut self.ingest_title);
                    ui.label(tl!("Tags (comma separated):"));
                    ui.text_edit_singleline(&mut self.ingest_tags);
                    if ui.button(tl!("📄 Ingest & Chunk")).clicked() {
                        self.run_ingest();
                    }
                });
                ui.label(tl!("Document Content (Markdown):"));
                ui.add(
                    egui::TextEdit::multiline(&mut self.ingest_content)
                        .desired_rows(6)
                        .desired_width(f32::INFINITY),
                );

                if let Some(ref res) = self.ingest_result {
                    if res["success"] == true {
                        ui.colored_label(
                            emerald_bright,
                            tlf!(
                                "Successfully indexed {chunks} chunks into tables: '{table}', '{vector}', '{fts}'",
                                "chunks" => res["chunks_indexed"],
                                "table" => res["target_table"],
                                "vector" => res["vector_table"],
                                "fts" => res["fts_table"]
                            ),
                        );
                    }
                }
            }
        }
    }

    pub(crate) fn view_rag(&mut self, ui: &mut egui::Ui) {
        let palette = self.skin.palette();
        let emerald_bright = palette.accent_ok;
        ui.heading(tl!(
            "RAG & In-Process Retrieval Workbench (BM25 + hashed word vectors)"
        ));
        ui.separator();

        ui.horizontal_wrapped(|ui| {
            ui.label(tl!("Search Query:"));
            ui.add(egui::TextEdit::singleline(&mut self.rag_text).desired_width(400.0));
            if ui.button(tl!("⚡ Search")).clicked() {
                self.run_rag_search();
            }
        });

        ui.separator();
        if let Some(ref res) = self.rag_results {
            egui::ScrollArea::both().show(ui, |ui| {
                if let Some(hits) = res["hits"].as_array() {
                    ui.colored_label(
                        emerald_bright,
                        tlf!(
                            "Retrieved {count} hits (retrieval mode: {mode}):",
                            "count" => hits.len(),
                            "mode" => said(res["mode"].as_str().unwrap_or("hybrid"))
                        ),
                    );
                    for (i, hit) in hits.iter().enumerate() {
                        skins::skin_card(ui, &palette, |ui| {
                            let score = hit
                                .get("rrf_score")
                                .or_else(|| hit.get("score"))
                                .and_then(|v| v.as_f64())
                                .unwrap_or(0.0);
                            ui.horizontal(|ui| {
                                ui.strong(tlf!(
                                    "#{rank}: ID {id}",
                                    "rank" => i + 1,
                                    "id" => hit["id"]
                                ));
                                ui.colored_label(
                                    emerald_bright,
                                    tlf!(
                                        "Similarity Score: {score}",
                                        "score" => format!("{:.4}", score)
                                    ),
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
