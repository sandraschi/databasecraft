//! Relational Canvas state: perspective history, saved perspectives, formulas, filters, paging, widths.

use super::*;

impl DatabaseCraftGui {
    pub fn push_perspective_history(&mut self) {
        if let Some(ref spec) = self.canvas_spec {
            self.perspective_undo_stack.push(spec.clone());
            if self.perspective_undo_stack.len() > 40 {
                self.perspective_undo_stack.remove(0);
            }
            self.perspective_redo_stack.clear();
        }
    }

    pub fn undo_perspective(&mut self) {
        if let Some(prev) = self.perspective_undo_stack.pop() {
            if let Some(curr) = self.canvas_spec.take() {
                self.perspective_redo_stack.push(curr);
            }
            self.canvas_root_table = Some(prev.root_table.clone());
            self.canvas_spec = Some(prev);
            self.run_canvas_query();
            self.status_message = tl!("Undid perspective change");
        }
    }

    pub fn redo_perspective(&mut self) {
        if let Some(next) = self.perspective_redo_stack.pop() {
            if let Some(curr) = self.canvas_spec.take() {
                self.perspective_undo_stack.push(curr);
            }
            self.canvas_root_table = Some(next.root_table.clone());
            self.canvas_spec = Some(next);
            self.run_canvas_query();
            self.status_message = tl!("Redid perspective change");
        }
    }

    pub fn refresh_saved_perspectives(&mut self) {
        if let Ok(list) = self.store.list_perspectives() {
            self.saved_perspectives = list;
        }
    }

    pub fn save_current_perspective(&mut self, name: &str) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return;
        }
        if let Some(ref spec) = self.canvas_spec {
            if let Ok(json) = serde_json::to_string(spec) {
                if self
                    .store
                    .save_perspective(trimmed, &spec.root_table, &json)
                    .is_ok()
                {
                    self.active_perspective_name = Some(trimmed.to_string());
                    self.refresh_saved_perspectives();
                    self.status_message = tlf!("Saved perspective '{name}'", "name" => trimmed);
                }
            }
        }
    }

    pub fn load_saved_perspective(&mut self, name: &str) {
        if let Some((_, root_table, json)) = self
            .saved_perspectives
            .iter()
            .find(|(n, _, _)| n == name)
            .cloned()
        {
            if let Ok(spec) = serde_json::from_str::<CanvasSpec>(&json) {
                let prev = self.canvas_spec.clone();
                self.selected_table = Some(root_table.clone());
                self.init_canvas_for_table(&root_table);
                if let Some(p) = prev {
                    self.perspective_undo_stack.push(p);
                }
                self.canvas_spec = Some(spec);
                self.active_perspective_name = Some(name.to_string());
                self.active_tab = ActiveTab::Canvas;
                self.run_canvas_query();
                self.status_message = tlf!("Loaded perspective '{name}'", "name" => name);
            }
        }
    }

    pub fn delete_saved_perspective(&mut self, name: &str) {
        if self.store.delete_perspective(name).is_ok() {
            if self.active_perspective_name.as_deref() == Some(name) {
                self.active_perspective_name = None;
            }
            self.refresh_saved_perspectives();
            self.status_message = tlf!("Deleted perspective '{name}'", "name" => name);
        }
    }

    pub fn add_canvas_formula(&mut self, alias: String, expr: String) {
        if alias.trim().is_empty() || expr.trim().is_empty() {
            return;
        }
        self.push_perspective_history();
        if let Some(ref mut spec) = self.canvas_spec {
            spec.formulas
                .retain(|f| !f.alias.eq_ignore_ascii_case(&alias));
            spec.formulas.push(CanvasFormula { alias, expr });
        }
        self.run_canvas_query();
    }

    pub fn remove_canvas_formula(&mut self, alias: &str) {
        self.push_perspective_history();
        if let Some(ref mut spec) = self.canvas_spec {
            spec.formulas
                .retain(|f| !f.alias.eq_ignore_ascii_case(alias));
        }
        self.run_canvas_query();
    }

    pub fn add_canvas_filter(&mut self, column: String, op: FilterOp, value: Value) {
        self.push_perspective_history();
        if let Some(ref mut spec) = self.canvas_spec {
            spec.filters.push(CanvasFilter { column, op, value });
        }
        self.run_canvas_query();
    }

    pub fn remove_canvas_filter(&mut self, idx: usize) {
        self.push_perspective_history();
        if let Some(ref mut spec) = self.canvas_spec {
            if idx < spec.filters.len() {
                spec.filters.remove(idx);
            }
        }
        self.run_canvas_query();
    }

    pub fn clear_canvas_filters(&mut self) {
        self.push_perspective_history();
        if let Some(ref mut spec) = self.canvas_spec {
            spec.filters.clear();
        }
        self.run_canvas_query();
    }

    pub fn set_column_visibility(&mut self, col_name: &str, visible: bool) {
        self.push_perspective_history();
        if let Some(ref mut spec) = self.canvas_spec {
            if let Some(c) = spec.columns.iter_mut().find(|c| c.name == col_name) {
                c.visible = visible;
            }
        }
        self.run_canvas_query();
    }

    pub fn set_canvas_page_size(&mut self, page_size: usize) {
        if let Some(ref mut spec) = self.canvas_spec {
            spec.limit = Some(page_size.max(1));
            spec.offset = Some(0);
        }
        self.run_canvas_query();
    }

    pub fn next_canvas_page(&mut self) {
        if let Some(ref mut spec) = self.canvas_spec {
            let limit = spec.limit.unwrap_or(50).max(1);
            let cur_offset = spec.offset.unwrap_or(0);
            spec.limit = Some(limit);
            spec.offset = Some(cur_offset + limit);
        }
        self.run_canvas_query();
    }

    pub fn prev_canvas_page(&mut self) {
        if let Some(ref mut spec) = self.canvas_spec {
            let limit = spec.limit.unwrap_or(50).max(1);
            let cur_offset = spec.offset.unwrap_or(0);
            spec.limit = Some(limit);
            spec.offset = Some(cur_offset.saturating_sub(limit));
        }
        self.run_canvas_query();
    }

    pub fn import_local_file(&mut self, path_str: &str, table_name: &str) {
        let trimmed_path = path_str.trim();
        let trimmed_table = table_name.trim();
        if trimmed_path.is_empty() || trimmed_table.is_empty() {
            self.import_status = Some(tl!("Provide both file path and target table name."));
            return;
        }
        let content = match std::fs::read_to_string(trimmed_path) {
            Ok(c) => c,
            Err(e) => {
                self.import_status = Some(tlf!("Failed to read file: {error}", "error" => e));
                return;
            }
        };
        let is_json = trimmed_path.to_lowercase().ends_with(".json");
        let res = if is_json {
            self.store.import_json_str(trimmed_table, &content)
        } else {
            self.store.import_csv_str(trimmed_table, &content)
        };
        match res {
            Ok(count) => {
                self.refresh_tables();
                self.selected_table = Some(trimmed_table.to_string());
                self.load_table_data(trimmed_table);
                self.init_canvas_for_table(trimmed_table);
                self.active_tab = ActiveTab::Canvas;
                self.import_status = Some(
                    tlf!("Imported {count} rows into '{table}'.", "count" => count, "table" => trimmed_table),
                );
                self.status_message = tlf!("Imported {count} rows into '{table}'", "count" => count, "table" => trimmed_table);
                self.import_dialog_open = false;
            }
            Err(e) => {
                self.import_status = Some(tlf!("Import error: {error}", "error" => e));
            }
        }
    }

    #[cfg(test)]
    pub fn set_nested_column_visibility(&mut self, rel_name: &str, col_name: &str, visible: bool) {
        if let Some(ref mut spec) = self.canvas_spec {
            if let Some(rel) = spec
                .nested_relations
                .iter_mut()
                .find(|r| r.relation_name.eq_ignore_ascii_case(rel_name))
            {
                if let Some(c) = rel.columns.iter_mut().find(|c| c.name == col_name) {
                    c.visible = visible;
                }
            }
        }
        self.run_canvas_query();
    }

    pub fn add_canvas_aggregation(
        &mut self,
        target_rel: Option<String>,
        col: String,
        func: AggFunc,
        alias: String,
    ) {
        if let Some(ref mut spec) = self.canvas_spec {
            spec.aggregations
                .retain(|a| !a.alias.eq_ignore_ascii_case(&alias));
            spec.aggregations.push(CanvasAggregation {
                target_relation: target_rel,
                target_col: col,
                func,
                alias,
            });
        }
        self.run_canvas_query();
    }

    pub fn remove_canvas_aggregation(&mut self, alias: &str) {
        if let Some(ref mut spec) = self.canvas_spec {
            spec.aggregations
                .retain(|a| !a.alias.eq_ignore_ascii_case(alias));
        }
        self.run_canvas_query();
    }

    pub fn get_column_width(&self, col_key: &str) -> f32 {
        if let Some(&w) = self.canvas_column_widths.get(col_key) {
            return w;
        }
        if let Some(ref spec) = self.canvas_spec {
            if let Some(c) = spec.columns.iter().find(|c| {
                c.name.eq_ignore_ascii_case(col_key)
                    || c.alias
                        .as_deref()
                        .unwrap_or("")
                        .eq_ignore_ascii_case(col_key)
            }) {
                if let Some(w) = c.width_px {
                    return w as f32;
                }
            }
            if let Some(l) = spec
                .inlined_lookups
                .iter()
                .find(|l| l.alias.eq_ignore_ascii_case(col_key))
            {
                if let Some(w) = l.width_px {
                    return w as f32;
                }
            }
        }
        match self.canvas_density {
            CanvasDensity::Compact => 110.0,
            CanvasDensity::Standard => 135.0,
            CanvasDensity::Relaxed => 160.0,
        }
    }

    pub fn set_column_width(&mut self, col_key: &str, width: f32) {
        let clamped = width.clamp(55.0, 800.0);
        self.canvas_column_widths
            .insert(col_key.to_string(), clamped);
        if let Some(ref mut spec) = self.canvas_spec {
            spec.set_column_width(col_key, clamped.round() as u32);
        }
    }

    pub fn reorder_canvas_column(&mut self, from_col: &str, to_col: &str, drop_after: bool) {
        if let Some(ref mut spec) = self.canvas_spec {
            if spec.reorder_columns(from_col, to_col, drop_after) {
                self.run_canvas_query();
            }
        }
    }
}
