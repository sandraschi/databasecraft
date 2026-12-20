//! Relational canvas view.

use super::*;

impl DatabaseCraftGui {
    pub(crate) fn view_canvas(&mut self, ui: &mut egui::Ui) {
        self.canvas_toolbar(ui);
        self.canvas_chips(ui);
        self.canvas_sql_drawer(ui);
        self.canvas_grid(ui);
        self.canvas_field_selector(ui);
    }

    pub(crate) fn canvas_field_selector(&mut self, ui: &mut egui::Ui) {
        // Field Selector Modal Palette Window
        if self.canvas_field_selector_open {
            let mut is_open = true;
            egui::Window::new(tl!("Fields & Joins"))
                .id(egui::Id::unique("canvas_fields_joins_window"))
                .open(&mut is_open)
                .default_width(390.0)
                .show(ui.ctx(), |ui| {
                    ui.horizontal(|ui| {
                        ui.strong(tl!("Root Table Columns"));
                        if ui.small_button(tl!("Show All")).clicked() {
                            if let Some(ref mut spec) = self.canvas_spec {
                                for c in &mut spec.columns {
                                    c.visible = true;
                                }
                            }
                        }
                        if ui.small_button(tl!("Hide All")).clicked() {
                            if let Some(ref mut spec) = self.canvas_spec {
                                for c in &mut spec.columns {
                                    c.visible = false;
                                }
                            }
                        }
                    });
                    ui.separator();

                    let mut move_col_action: Option<(String, String, bool)> = None;
                    if let Some(ref mut spec) = self.canvas_spec {
                        for i in 0..spec.columns.len() {
                            let col_name = spec.columns[i].name.clone();
                            ui.horizontal(|ui| {
                                ui.checkbox(&mut spec.columns[i].visible, &col_name);
                                if i > 0 && ui.small_button("▲").clicked() {
                                    let prev_name = spec.columns[i - 1].name.clone();
                                    move_col_action = Some((col_name.clone(), prev_name, false));
                                }
                                if i + 1 < spec.columns.len() && ui.small_button("▼").clicked() {
                                    let next_name = spec.columns[i + 1].name.clone();
                                    move_col_action = Some((col_name, next_name, true));
                                }
                            });
                        }

                        if !spec.nested_relations.is_empty() {
                            ui.separator();
                            ui.strong(tl!("Nested Relation Columns"));
                            for rel in &mut spec.nested_relations {
                                ui.label(egui::RichText::new(&rel.relation_name).strong());
                                ui.horizontal_wrapped(|ui| {
                                    for c in &mut rel.columns {
                                        ui.checkbox(&mut c.visible, &c.name);
                                    }
                                });
                            }
                        }
                    }
                    if let Some((from, to, drop_after)) = move_col_action {
                        self.reorder_canvas_column(&from, &to, drop_after);
                    }

                    ui.separator();
                    ui.strong(tl!("Add Inline Rollup Metric:"));
                    ui.horizontal(|ui| {
                        ui.label(tl!("Target Col:"));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.canvas_rollup_col)
                                .desired_width(70.0),
                        );

                        ui.label(tl!("Func:"));
                        ui.selectable_value(&mut self.canvas_rollup_func, AggFunc::Sum, "SUM");
                        ui.selectable_value(&mut self.canvas_rollup_func, AggFunc::Count, "COUNT");
                        ui.selectable_value(&mut self.canvas_rollup_func, AggFunc::Avg, "AVG");
                        ui.selectable_value(&mut self.canvas_rollup_func, AggFunc::Min, "MIN");
                        ui.selectable_value(&mut self.canvas_rollup_func, AggFunc::Max, "MAX");

                        ui.label(tl!("Alias:"));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.canvas_rollup_alias)
                                .desired_width(80.0),
                        );
                    });

                    let sprout_options: Vec<String> = self
                        .canvas_spec
                        .as_ref()
                        .map(|s| {
                            s.nested_relations
                                .iter()
                                .map(|nr| nr.relation_name.clone())
                                .collect()
                        })
                        .unwrap_or_default();

                    let target_relation: Option<String> = sprout_options.first().cloned();

                    if ui.button(tl!("+ Add Rollup")).clicked() {
                        let col = self.canvas_rollup_col.clone();
                        let func = self.canvas_rollup_func;
                        let alias = self.canvas_rollup_alias.clone();
                        self.add_canvas_aggregation(target_relation, col, func, alias);
                    }

                    ui.separator();
                    ui.strong(tl!("Add Calculated Formula Column (fx):"));
                    ui.horizontal(|ui| {
                        ui.label(tl!("Alias:"));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.formula_draft_alias)
                                .desired_width(90.0),
                        );
                        ui.label(tl!("Expr:"));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.formula_draft_expr)
                                .hint_text(tl!("e.g. freight * 1.15"))
                                .desired_width(140.0),
                        );
                    });
                    if ui.button(tl!("+ Add Formula")).clicked() {
                        let alias = self.formula_draft_alias.clone();
                        let expr = self.formula_draft_expr.clone();
                        self.add_canvas_formula(alias, expr);
                        self.formula_draft_expr.clear();
                    }

                    ui.add_space(8.0);
                    if ui.button(tl!("Close Palette")).clicked() {
                        self.canvas_field_selector_open = false;
                    }
                });
            if !is_open {
                self.canvas_field_selector_open = false;
            }
        }
    }
}
