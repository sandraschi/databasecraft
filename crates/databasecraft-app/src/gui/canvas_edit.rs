//! Relational Canvas: open a table, sprout and inline relations, sort, cell edits with undo.

use super::*;

impl DatabaseCraftGui {
    pub fn init_canvas_for_table(&mut self, table_name: &str) {
        self.canvas_root_table = Some(table_name.to_string());

        let schema_res = self.runtime.block_on(dispatch(
            Command::SchemaInspect {
                table: Some(table_name.to_string()),
            },
            &self.store,
        ));

        let mut cols = Vec::new();
        if let Some(tbl) = schema_res.get("table") {
            if let Some(arr) = tbl.get("columns").and_then(|v| v.as_array()) {
                for c in arr {
                    if let Some(name) = c.get("name").and_then(|v| v.as_str()) {
                        cols.push(CanvasColumn::new(name));
                    }
                }
            }
        }
        if cols.is_empty() {
            cols.push(CanvasColumn::new("id"));
        }

        let rel_res = self.runtime.block_on(dispatch(
            Command::SchemaRelations {
                table: table_name.to_string(),
            },
            &self.store,
        ));

        let mut forward_relations = Vec::new();
        let mut reverse_relations = Vec::new();
        if rel_res["success"] == true {
            if let Some(arr) = rel_res["forward_relations"].as_array() {
                for r in arr {
                    if let Ok(sr) = serde_json::from_value::<
                        databasecraft_core::canvas::SchemaRelation,
                    >(r.clone())
                    {
                        forward_relations.push(sr);
                    }
                }
            }
            if let Some(arr) = rel_res["reverse_relations"].as_array() {
                for r in arr {
                    if let Ok(sr) = serde_json::from_value::<
                        databasecraft_core::canvas::SchemaRelation,
                    >(r.clone())
                    {
                        reverse_relations.push(sr);
                    }
                }
            }
        }
        self.canvas_relations = Some(TableRelations {
            table: table_name.to_string(),
            forward_relations,
            reverse_relations,
        });

        let spec = CanvasSpec {
            root_table: table_name.to_string(),
            columns: cols,
            inlined_lookups: Vec::new(),
            nested_relations: Vec::new(),
            aggregations: Vec::new(),
            formulas: Vec::new(),
            filters: Vec::new(),
            sort: Vec::new(),
            limit: Some(50),
            offset: None,
        };

        self.perspective_undo_stack.clear();
        self.perspective_redo_stack.clear();
        self.active_perspective_name = None;
        self.canvas_spec = Some(spec);
        self.run_canvas_query();
    }

    pub fn run_canvas_query(&mut self) {
        if let Some(ref spec) = self.canvas_spec.clone() {
            let start = Instant::now();
            let res = self.runtime.block_on(dispatch(
                Command::CanvasQuery { spec: spec.clone() },
                &self.store,
            ));
            self.canvas_latency_ms = Some(start.elapsed().as_millis());
            self.canvas_result = Some(res);
        }
    }

    pub fn sprout_relation(&mut self, rel_name: &str, is_reverse: bool) {
        if let (Some(ref mut spec), Some(ref relations)) =
            (&mut self.canvas_spec, &self.canvas_relations)
        {
            let candidate = if is_reverse {
                relations
                    .reverse_relations
                    .iter()
                    .find(|r| r.relation_name.eq_ignore_ascii_case(rel_name))
            } else {
                relations
                    .forward_relations
                    .iter()
                    .find(|r| r.relation_name.eq_ignore_ascii_case(rel_name))
            };

            if let Some(r) = candidate {
                let schema_res = self.runtime.block_on(dispatch(
                    Command::SchemaInspect {
                        table: Some(r.table.clone()),
                    },
                    &self.store,
                ));
                let mut child_cols = Vec::new();
                if let Some(tbl) = schema_res.get("table") {
                    if let Some(arr) = tbl.get("columns").and_then(|v| v.as_array()) {
                        for c in arr {
                            if let Some(name) = c.get("name").and_then(|v| v.as_str()) {
                                child_cols.push(CanvasColumn::new(name));
                            }
                        }
                    }
                }
                if child_cols.is_empty() {
                    child_cols.push(CanvasColumn::new("id"));
                }

                let nested = CanvasNestedRelation {
                    relation_name: r.relation_name.clone(),
                    target_table: r.table.clone(),
                    parent_key_col: r.source_col.clone(),
                    foreign_key_col: r.target_col.clone(),
                    is_reverse,
                    columns: child_cols,
                    inlined_lookups: Vec::new(),
                    nested_relations: Vec::new(),
                    aggregations: Vec::new(),
                    filters: Vec::new(),
                    limit: None,
                };

                spec.nested_relations.retain(|existing| {
                    !existing
                        .relation_name
                        .eq_ignore_ascii_case(&r.relation_name)
                });
                spec.nested_relations.push(nested);
            }
        }
        self.run_canvas_query();
    }

    pub fn inline_foreign_key(&mut self, rel_name: &str) {
        if let (Some(ref mut spec), Some(ref relations)) =
            (&mut self.canvas_spec, &self.canvas_relations)
        {
            if let Some(r) = relations
                .forward_relations
                .iter()
                .find(|r| r.relation_name.eq_ignore_ascii_case(rel_name))
            {
                let display_col = suggest_display_column(&self.store, &r.table)
                    .unwrap_or_else(|_| "name".to_string());
                let alias = format!("{}_{}", r.relation_name, display_col);

                let lookup = CanvasInlinedLookup {
                    local_fk_col: r.source_col.clone(),
                    foreign_table: r.table.clone(),
                    foreign_pk_col: r.target_col.clone(),
                    display_col,
                    alias: alias.clone(),
                    width_px: None,
                };

                spec.inlined_lookups
                    .retain(|existing| !existing.alias.eq_ignore_ascii_case(&alias));
                spec.inlined_lookups.push(lookup);
            }
        }
        self.run_canvas_query();
    }

    pub fn remove_inlined_lookup(&mut self, alias: &str) {
        self.push_perspective_history();
        if let Some(ref mut spec) = self.canvas_spec {
            spec.inlined_lookups
                .retain(|l| !l.alias.eq_ignore_ascii_case(alias));
        }
        self.run_canvas_query();
    }

    pub fn toggle_canvas_sort(&mut self, col_name: &str) {
        self.push_perspective_history();
        if let Some(ref mut spec) = self.canvas_spec {
            let existing_idx = spec
                .sort
                .iter()
                .position(|s| s.column.eq_ignore_ascii_case(col_name));
            if let Some(idx) = existing_idx {
                if !spec.sort[idx].descending {
                    // Switch ASC -> DESC
                    spec.sort[idx].descending = true;
                } else {
                    // Switch DESC -> None (remove sort)
                    spec.sort.remove(idx);
                }
            } else {
                // Add ASC
                spec.sort.push(CanvasSort {
                    column: col_name.to_string(),
                    descending: false,
                });
            }
        }
        self.run_canvas_query();
    }

    pub fn start_cell_edit(
        &mut self,
        table: String,
        pk_col: String,
        pk_val: Value,
        col: String,
        shown: String,
    ) {
        if pk_val.is_null() {
            let why = tlf!(
                "the key column {column} is not shown here, so the row cannot be identified",
                "column" => pk_col
            );
            self.status_message = tlf!("Cell update failed: {error}", "error" => why);
            return;
        }
        self.active_cell_edit = Some(ActiveCellEdit {
            table,
            pk_col,
            pk_val,
            col,
            initial_str: shown.clone(),
            edit_str: shown,
        });
    }

    pub fn commit_cell_edit(&mut self) {
        if let Some(edit) = self.active_cell_edit.take() {
            if edit.edit_str == edit.initial_str {
                return; // nothing typed, nothing written
            }
            // NULL in capitals empties a cell of any type; all else follows the column.
            let parsed_val = if edit.edit_str == "NULL" {
                Value::Null
            } else {
                databasecraft_core::cell_text::typed_value(
                    &self.store,
                    &edit.table,
                    &edit.col,
                    &edit.edit_str,
                )
            };

            let res = self.runtime.block_on(dispatch(
                Command::UpdateCell {
                    table: edit.table.clone(),
                    pk_col: edit.pk_col.clone(),
                    pk_val: edit.pk_val.clone(),
                    col: edit.col.clone(),
                    new_val: parsed_val.clone(),
                },
                &self.store,
            ));

            if res["success"] == true {
                self.cell_undo_stack.push(CellMutation {
                    table: edit.table,
                    pk_col: edit.pk_col,
                    pk_val: edit.pk_val,
                    col: edit.col,
                    old_val: res["old_val"].clone(),
                    new_val: parsed_val,
                });
                self.cell_redo_stack.clear();
                self.status_message = tl!("Cell updated successfully");
                self.run_canvas_query();
                if let Some(ref t) = self.selected_table.clone() {
                    self.load_table_data(t);
                }
            } else {
                self.status_message = tlf!("Cell update failed: {error}", "error" => res["error"]);
            }
        }
    }

    pub fn cancel_cell_edit(&mut self) {
        self.active_cell_edit = None;
    }

    pub fn undo_cell_mutation(&mut self) {
        if let Some(mutation) = self.cell_undo_stack.pop() {
            // An edit of the key itself: the row now goes by the new key.
            let key = if mutation.col.eq_ignore_ascii_case(&mutation.pk_col) {
                &mutation.new_val
            } else {
                &mutation.pk_val
            };
            let res = self.runtime.block_on(dispatch(
                Command::UpdateCell {
                    table: mutation.table.clone(),
                    pk_col: mutation.pk_col.clone(),
                    pk_val: key.clone(),
                    col: mutation.col.clone(),
                    new_val: mutation.old_val.clone(),
                },
                &self.store,
            ));
            if res["success"] == true {
                self.cell_redo_stack.push(mutation);
                self.status_message = tl!("Undid last cell edit");
                self.run_canvas_query();
                if let Some(ref t) = self.selected_table.clone() {
                    self.load_table_data(t);
                }
            } else {
                // Only a busy file is worth another try. Kept otherwise, it would block earlier ones.
                if res.to_string().contains("locked") {
                    self.cell_undo_stack.push(mutation);
                }
                self.status_message = tlf!("Cell update failed: {error}", "error" => res["error"]);
            }
        }
    }

    pub fn redo_cell_mutation(&mut self) {
        if let Some(mutation) = self.cell_redo_stack.pop() {
            let res = self.runtime.block_on(dispatch(
                Command::UpdateCell {
                    table: mutation.table.clone(),
                    pk_col: mutation.pk_col.clone(),
                    pk_val: mutation.pk_val.clone(),
                    col: mutation.col.clone(),
                    new_val: mutation.new_val.clone(),
                },
                &self.store,
            ));
            if res["success"] == true {
                self.cell_undo_stack.push(mutation);
                self.status_message = tl!("Redid cell edit");
                self.run_canvas_query();
                if let Some(ref t) = self.selected_table.clone() {
                    self.load_table_data(t);
                }
            } else {
                // Only a busy file is worth another try. Kept otherwise, it would block earlier ones.
                if res.to_string().contains("locked") {
                    self.cell_redo_stack.push(mutation);
                }
                self.status_message = tlf!("Cell update failed: {error}", "error" => res["error"]);
            }
        }
    }

    pub fn remove_sprouted_relation(&mut self, rel_name: &str) {
        self.push_perspective_history();
        if let Some(ref mut spec) = self.canvas_spec {
            spec.nested_relations
                .retain(|r| !r.relation_name.eq_ignore_ascii_case(rel_name));
        }
        self.run_canvas_query();
    }
}
