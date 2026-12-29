//! Table, SQL, NLQ, AI and doctor actions behind the views.

use super::*;

impl DatabaseCraftGui {
    pub fn refresh_tables(&mut self) {
        let status = self
            .runtime
            .block_on(dispatch(Command::Status, &self.store));
        let mut tables = Vec::new();
        if let Some(arr) = status["tables"].as_array() {
            for t in arr {
                if let Some(s) = t.as_str() {
                    tables.push(s.to_string());
                }
            }
        }
        self.tables = tables;
        if self.selected_table.is_none() {
            self.selected_table = self.tables.first().cloned();
        }
    }

    pub fn load_table_data(&mut self, table: &str) {
        let sql = format!("SELECT * FROM \"{table}\" LIMIT 100;");
        let start = Instant::now();
        let res = self
            .runtime
            .block_on(dispatch(Command::Query { sql }, &self.store));
        self.query_latency_ms = Some(start.elapsed().as_millis());
        self.table_rows = Some(res);
    }

    pub fn execute_sql(&mut self) {
        let sql = self.sql_query.clone();
        let start = Instant::now();
        let res = self
            .runtime
            .block_on(dispatch(Command::Query { sql }, &self.store));
        let elapsed = start.elapsed().as_millis();
        self.query_latency_ms = Some(elapsed);

        if res["success"] == true {
            self.status_message = tlf!(
                "Query executed in {ms} ms: {rows} rows returned",
                "ms" => elapsed,
                "rows" => res["row_count"]
            );
        } else {
            self.status_message = tlf!("SQL error: {error}", "error" => res["error"]);
        }
        self.query_result = Some(res);
        self.refresh_tables();
    }

    /// Write the SQL console's last result to `path` as CSV. Returns the rows written.
    pub fn export_query_csv_to(&mut self, path: &Path) -> Result<usize, String> {
        let res = self
            .query_result
            .as_ref()
            .filter(|r| r["success"] == true && r["columns"].is_array())
            .ok_or_else(|| tl!("Run a query first: there is no result to export."))?;
        let n = databasecraft_core::csv_export::write_result(path, res).map_err(
            |e| tlf!("Could not write {path}: {error}", "path" => path.display(), "error" => e),
        )?;
        self.status_message = tlf!(
            "Exported {count} rows to {path}",
            "count" => n,
            "path" => path.display()
        );
        Ok(n)
    }

    /// Ask where to save, then export the last result as CSV.
    pub fn dialog_export_query_csv(&mut self) {
        if self.query_result.is_none() {
            self.status_message = tl!("Run a query first: there is no result to export.");
            return;
        }
        let picked = rfd::FileDialog::new()
            .set_title(tl!("Export query result as CSV"))
            .add_filter(tl!("CSV file"), &["csv"])
            .set_file_name("query.csv")
            .save_file();
        if let Some(path) = picked {
            if let Err(msg) = self.export_query_csv_to(&path) {
                self.status_message = msg;
            }
        }
    }

    /// Translate the question on a background thread (a local model can take seconds),
    /// so the window stays responsive. `poll_nlq` picks up the result.
    pub fn run_nlq(&mut self) {
        if self.nlq_pending.is_some() {
            self.status_message = tl!("Still translating the previous question...");
            return;
        }
        let prompt = self.nlq_prompt.clone();
        let engine = Some(self.nlq_engine.clone());
        let store = self.store.clone();
        let rt = self.runtime.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let res = rt.block_on(dispatch(Command::AiNlToSql { prompt, engine }, &store));
            let _ = tx.send(res);
        });
        self.nlq_pending = Some(rx);
        self.nlq_started = Some(Instant::now());
        self.status_message = tl!("Translating question to SQL...");
    }

    /// Same as `run_nlq` but waits for the answer (tests).
    #[cfg(test)]
    pub fn run_nlq_blocking(&mut self) {
        self.nlq_started = Some(Instant::now());
        let prompt = self.nlq_prompt.clone();
        let engine = Some(self.nlq_engine.clone());
        let res = self
            .runtime
            .block_on(dispatch(Command::AiNlToSql { prompt, engine }, &self.store));
        self.apply_nlq_result(res);
    }

    /// Collect a finished background translation, if any.
    pub fn poll_nlq(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.nlq_pending else {
            return;
        };
        match rx.try_recv() {
            Ok(res) => {
                self.nlq_pending = None;
                self.apply_nlq_result(res);
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(150));
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.nlq_pending = None;
                self.status_message = tl!("Translation worker stopped without an answer");
            }
        }
    }

    pub(crate) fn apply_nlq_result(&mut self, res: Value) {
        if let Some(start) = self.nlq_started.take() {
            self.query_latency_ms = Some(start.elapsed().as_millis());
        }
        self.nlq_write_confirmed = false;
        if res["success"] == true {
            if let Some(sql_str) = res["sql"].as_str() {
                self.sql_query = sql_str.to_string();
            }
            let effect = if res["read_only"] == true {
                tl!("read-only")
            } else {
                tl!("WRITES DATA")
            };
            self.status_message = if res["engine"] == "llm" {
                tlf!(
                    "SQL from local model {model} ({effect}, compiled by SQLite, not run yet). Review, then Run.",
                    "model" => res["model"].as_str().unwrap_or("?"),
                    "effect" => effect
                )
            } else {
                match res["fallback_reason"].as_str() {
                    Some(reason) => {
                        tlf!("SQL from keyword matcher ({effect}); no model used: {reason}", "effect" => effect, "reason" => reason)
                    }
                    None => tlf!("SQL from keyword matcher ({effect})", "effect" => effect),
                }
            };
        } else {
            self.status_message = tlf!("NLQ error: {error}", "error" => res["error"]);
        }
        self.nlq_result = Some(res);
    }

    /// Engine picker and status line shared by the Query console and the AI tab.
    pub(crate) fn nlq_engine_picker(&mut self, ui: &mut egui::Ui) {
        egui::ComboBox::from_id_salt("nlq_engine")
            .selected_text(match self.nlq_engine.as_str() {
                "llm" => tl!("Local model only"),
                "keyword" => tl!("Keyword matcher"),
                _ => tl!("Auto (model, else keywords)"),
            })
            .show_ui(ui, |ui| {
                let auto = tl!("Auto (model, else keywords)");
                let llm = tl!("Local model only");
                let keyword = tl!("Keyword matcher");
                for (engine, label) in [("auto", auto), ("llm", llm), ("keyword", keyword)] {
                    ui.selectable_value(&mut self.nlq_engine, engine.to_string(), label);
                }
            })
            .response
            .on_hover_text(tl!(
                "Local model: Ollama on this machine (DATABASECRAFT_OLLAMA_URL, DATABASECRAFT_NLQ_MODEL). Cloud models are never auto-picked."
            ));
        if self.nlq_pending.is_some() {
            ui.spinner();
            let secs = self.nlq_started.map(|s| s.elapsed().as_secs()).unwrap_or(0);
            ui.label(tlf!("thinking... {secs}s", "secs" => secs));
        }
    }

    /// One line saying which engine produced the SQL and whether it writes data.
    pub(crate) fn nlq_engine_line(ui: &mut egui::Ui, res: &Value, palette: &skins::SkinPalette) {
        let amber = palette.accent_warn;
        let red = palette.accent_b;
        if res["engine"] == "llm" {
            ui.label(tlf!(
                "Engine: local model {model} - SQL compiled by SQLite, not executed",
                "model" => res["model"].as_str().unwrap_or("?")
            ));
        } else {
            ui.label(tlf!(
                "Engine: keyword matcher (rough match strength {pct}%)",
                "pct" => format!("{:.0}", res["confidence"].as_f64().unwrap_or(0.0) * 100.0)
            ));
            if let Some(reason) = res["fallback_reason"].as_str() {
                ui.colored_label(amber, tlf!("No model used: {reason}", "reason" => reason));
            }
        }
        if res["read_only"] == false {
            ui.colored_label(
                red,
                tl!("This statement changes data. Review it before running."),
            );
        }
    }

    pub fn run_dedupe(&mut self) {
        let table = match self.selected_table.as_deref() {
            Some(t) => t.to_string(),
            None => {
                self.status_message = tl!("No table selected for deduplication");
                return;
            }
        };
        let column = self.dedupe_column.clone();
        let threshold = self.dedupe_threshold;
        let res = self.runtime.block_on(dispatch(
            Command::AiSemanticDedupe {
                table,
                column,
                threshold: Some(threshold),
            },
            &self.store,
        ));
        self.dedupe_result = Some(res);
        self.status_message = tl!("Duplicate scan complete (word-overlap similarity)");
    }

    pub fn run_advisor(&mut self) {
        let res = self
            .runtime
            .block_on(dispatch(Command::AiSchemaAdvisor, &self.store));
        self.advisor_result = Some(res);
        self.status_message = tl!("Schema and Index Advisor scan complete");
    }

    pub fn run_synthetic(&mut self) {
        let table = match self.selected_table.as_deref() {
            Some(t) => t.to_string(),
            None => {
                self.status_message = tl!("No table selected for synthetic rows");
                return;
            }
        };
        let count = self.synthetic_count;
        let insert = self.synthetic_insert;
        let res = self.runtime.block_on(dispatch(
            Command::AiGenerateSynthetic {
                table: table.clone(),
                count,
                insert: Some(insert),
            },
            &self.store,
        ));
        self.synthetic_result = Some(res);
        if insert {
            self.load_table_data(&table);
            self.status_message = tlf!(
                "Generated and inserted {count} synthetic rows into '{table}'",
                "count" => count,
                "table" => table
            );
        } else {
            self.status_message = tlf!(
                "Generated preview of {count} synthetic rows for '{table}'",
                "count" => count,
                "table" => table
            );
        }
    }

    pub fn run_ingest(&mut self) {
        let title = self.ingest_title.clone();
        let content = self.ingest_content.clone();
        let tags: Vec<String> = self
            .ingest_tags
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let res = self.runtime.block_on(dispatch(
            Command::AiIngestDocument {
                title,
                content,
                tags: Some(tags),
            },
            &self.store,
        ));
        self.ingest_result = Some(res);
        self.refresh_tables();
        self.status_message =
            tl!("Document chunked and ingested into relational, vector, and FTS tables");
    }

    pub fn run_profiler(&mut self) {
        let table = match self.selected_table.as_deref() {
            Some(t) => t.to_string(),
            None => {
                self.status_message = tl!("No table selected for profiling");
                return;
            }
        };
        let res = self
            .runtime
            .block_on(dispatch(Command::DataProfile { table }, &self.store));
        self.profiler_result = Some(res);
        self.status_message = tl!("Table profiling metrics computed");
    }

    pub fn run_diagnostics(&mut self) {
        let res = self
            .runtime
            .block_on(dispatch(Command::Diagnose, &self.store));
        let status = res["report"]["status"].as_str().unwrap_or("UNKNOWN");
        self.status_message =
            tlf!("Integrity check finished: [{status}]", "status" => said(status));
        self.diagnostic_report = Some(res);
    }

    pub fn load_blueprints(&mut self) {
        let res = self
            .runtime
            .block_on(dispatch(Command::ListBlueprints, &self.store));
        self.constructor_blueprints_list = Some(res);
    }

    pub fn construct_database(&mut self) {
        let blueprint = self.constructor_blueprint.clone();
        let seed = self.constructor_seed;
        let search = self.constructor_search;
        let res = self.runtime.block_on(dispatch(
            Command::Construct {
                blueprint: blueprint.clone(),
                seed_sample_data: Some(seed),
                enable_search_indexes: Some(search),
            },
            &self.store,
        ));
        self.constructor_result = Some(res);
        self.refresh_tables();
        self.status_message = tlf!(
            "Constructed turnkey domain database blueprint '{blueprint}'",
            "blueprint" => blueprint
        );
    }

    pub fn run_repair(&mut self, action: &str) {
        let salvage = if action == "salvage" {
            Some(self.salvage_path.clone())
        } else {
            None
        };
        let res = self.runtime.block_on(dispatch(
            Command::Repair {
                action: action.to_string(),
                salvage_path: salvage,
            },
            &self.store,
        ));
        self.repair_report = Some(res);
        self.refresh_tables();
        self.run_diagnostics();
    }
}
