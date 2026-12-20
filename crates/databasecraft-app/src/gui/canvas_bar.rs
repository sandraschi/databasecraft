//! Relational Canvas: toolbar, relation and filter chips, SQL drawer.

use super::*;

impl DatabaseCraftGui {
    pub(crate) fn canvas_toolbar(&mut self, ui: &mut egui::Ui) {
        let palette = CanvasPalette::from_ui(ui);
        let current_table = self
            .canvas_root_table
            .clone()
            .or_else(|| self.selected_table.clone())
            .unwrap_or_else(|| "None".to_string());

        // Top control bar
        ui.horizontal(|ui| {
            ui.colored_label(
                palette.accent_primary,
                egui::RichText::new(tl!("Relational Canvas")).strong(),
            );
            ui.separator();
            ui.label(tl!("Root:"));
            ui.colored_label(
                palette.text_primary,
                egui::RichText::new(&current_table).strong(),
            );

            ui.add_space(8.0);
            ui.label(tl!("Filter:"));
            ui.add(egui::TextEdit::singleline(&mut self.filter_text).desired_width(140.0));

            if ui.button(tl!("Fields & Joins")).clicked() {
                self.canvas_field_selector_open = !self.canvas_field_selector_open;
            }

            if ui
                .button(if self.canvas_show_sql_drawer {
                    tl!("Hide SQL")
                } else {
                    tl!("View SQL")
                })
                .clicked()
            {
                self.canvas_show_sql_drawer = !self.canvas_show_sql_drawer;
            }

            if ui.button(tl!("↻ Reload")).clicked() {
                self.run_canvas_query();
            }

            if !self.perspective_undo_stack.is_empty()
                && ui
                    .button(tlf!("↶ Undo ({n})", "n" => self.perspective_undo_stack.len()))
                    .on_hover_text(tl!("Undo perspective change"))
                    .clicked()
            {
                self.undo_perspective();
            }
            if !self.perspective_redo_stack.is_empty()
                && ui
                    .button(tlf!("↷ Redo ({n})", "n" => self.perspective_redo_stack.len()))
                    .on_hover_text(tl!("Redo perspective change"))
                    .clicked()
            {
                self.redo_perspective();
            }

            if ui.button(tl!("Save...")).clicked() {
                if self.save_perspective_name.is_empty() {
                    self.save_perspective_name = format!("{current_table}_view");
                }
                self.save_perspective_open = !self.save_perspective_open;
            }

            ui.separator();
            ui.label(tl!("Density:"));
            ui.selectable_value(
                &mut self.canvas_density,
                CanvasDensity::Compact,
                tl!("Compact"),
            );
            ui.selectable_value(
                &mut self.canvas_density,
                CanvasDensity::Standard,
                tl!("Standard"),
            );
            ui.selectable_value(
                &mut self.canvas_density,
                CanvasDensity::Relaxed,
                tl!("Relaxed"),
            );

            ui.separator();
            if !self.cell_undo_stack.is_empty()
                && ui
                    .button(tlf!("↩ Undo ({n})", "n" => self.cell_undo_stack.len()))
                    .clicked()
            {
                self.undo_cell_mutation();
            }
            if !self.cell_redo_stack.is_empty()
                && ui
                    .button(tlf!("↪ Redo ({n})", "n" => self.cell_redo_stack.len()))
                    .clicked()
            {
                self.redo_cell_mutation();
            }
            if !self.canvas_column_widths.is_empty() && ui.button(tl!("⇲ Reset Widths")).clicked()
            {
                self.canvas_column_widths.clear();
            }
        });

        if self.save_perspective_open {
            ui.horizontal(|ui| {
                ui.colored_label(palette.accent_primary, tl!("Save Perspective:"));
                ui.add(
                    egui::TextEdit::singleline(&mut self.save_perspective_name)
                        .hint_text(tl!("perspective name..."))
                        .desired_width(180.0),
                );
                if ui.button(tl!("Save")).clicked() && !self.save_perspective_name.trim().is_empty()
                {
                    let name = self.save_perspective_name.clone();
                    self.save_current_perspective(&name);
                    self.save_perspective_open = false;
                }
                if ui.button(tl!("Cancel")).clicked() {
                    self.save_perspective_open = false;
                }
            });
        }
    }

    pub(crate) fn canvas_chips(&mut self, ui: &mut egui::Ui) {
        let palette = CanvasPalette::from_ui(ui);

        // Sprout bar: Forward and reverse relationships discovered
        let mut sprout_action: Option<(String, bool)> = None;
        let mut inline_action: Option<String> = None;
        let mut remove_sprout_action: Option<String> = None;
        let mut remove_inline_action: Option<String> = None;
        let mut remove_agg_alias: Option<String> = None;
        let mut remove_formula_alias: Option<String> = None;
        let mut remove_filter_idx: Option<usize> = None;
        let mut add_filter_action: Option<(String, FilterOp, Value)> = None;
        let mut clear_filters_action = false;

        if let Some(ref rels) = self.canvas_relations.clone() {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(palette.text_muted, tl!("Relations:"));

                // Reverse relations (1:N)
                for r in &rels.reverse_relations {
                    let is_sprouted = self.canvas_spec.as_ref().is_some_and(|s| {
                        s.nested_relations
                            .iter()
                            .any(|nr| nr.relation_name.eq_ignore_ascii_case(&r.relation_name))
                    });

                    if is_sprouted {
                        if ui
                            .button(
                                egui::RichText::new(format!("✓ {} (1:N) ×", r.relation_name))
                                    .color(palette.tier1_sub_text)
                                    .strong(),
                            )
                            .clicked()
                        {
                            remove_sprout_action = Some(r.relation_name.clone());
                        }
                    } else if ui.button(format!("+ {} (1:N)", r.relation_name)).clicked() {
                        sprout_action = Some((r.relation_name.clone(), true));
                    }
                }

                // Forward relations (N:1)
                for r in &rels.forward_relations {
                    let is_sprouted = self.canvas_spec.as_ref().is_some_and(|s| {
                        s.nested_relations
                            .iter()
                            .any(|nr| nr.relation_name.eq_ignore_ascii_case(&r.relation_name))
                    });

                    if is_sprouted {
                        if ui
                            .button(
                                egui::RichText::new(format!("✓ {} (N:1) ×", r.relation_name))
                                    .color(palette.tier1_sub_text)
                                    .strong(),
                            )
                            .clicked()
                        {
                            remove_sprout_action = Some(r.relation_name.clone());
                        }
                    } else {
                        if ui.button(format!("+ {} (N:1)", r.relation_name)).clicked() {
                            sprout_action = Some((r.relation_name.clone(), false));
                        }
                        if ui
                            .button(tlf!("+ Inline: {name}", "name" => r.relation_name))
                            .clicked()
                        {
                            inline_action = Some(r.relation_name.clone());
                        }
                    }
                }

                // Active inlined lookups (Compact Joins)
                if let Some(ref spec) = self.canvas_spec {
                    for lookup in &spec.inlined_lookups {
                        if ui
                            .button(
                                egui::RichText::new(format!("✓ {} ×", lookup.alias))
                                    .color(palette.tier1_lookup_text)
                                    .strong(),
                            )
                            .clicked()
                        {
                            remove_inline_action = Some(lookup.alias.clone());
                        }
                    }
                }

                // Active rollups
                if let Some(ref spec) = self.canvas_spec {
                    for agg in &spec.aggregations {
                        if ui
                            .button(
                                egui::RichText::new(format!(
                                    "∑ {}: {:?}({}) ×",
                                    agg.alias, agg.func, agg.target_col
                                ))
                                .color(palette.tier1_rollup_text),
                            )
                            .clicked()
                        {
                            remove_agg_alias = Some(agg.alias.clone());
                        }
                    }
                    for formula in &spec.formulas {
                        if ui
                            .button(
                                egui::RichText::new(format!("fx {} ×", formula.alias))
                                    .color(palette.tier1_lookup_text),
                            )
                            .clicked()
                        {
                            remove_formula_alias = Some(formula.alias.clone());
                        }
                    }
                }
            });
        }

        // Active SQL Filter Chips & Inline Filter Builder
        if let Some(ref spec) = self.canvas_spec {
            let active_filters = spec.filters.clone();
            let col_names: Vec<String> = spec.columns.iter().map(|c| c.name.clone()).collect();
            if self.filter_draft_col.is_empty() {
                if let Some(first) = col_names.first() {
                    self.filter_draft_col = first.clone();
                }
            }

            ui.horizontal_wrapped(|ui| {
                ui.colored_label(palette.text_muted, tl!("Filters:"));
                for (idx, f) in active_filters.iter().enumerate() {
                    let op_str = match f.op {
                        FilterOp::Eq => "=",
                        FilterOp::Neq => "!=",
                        FilterOp::Gt => ">",
                        FilterOp::Gte => ">=",
                        FilterOp::Lt => "<",
                        FilterOp::Lte => "<=",
                        FilterOp::Like => "~",
                        FilterOp::IsNull => "IS NULL",
                        FilterOp::IsNotNull => "IS NOT NULL",
                    };
                    let chip_text = match f.op {
                        FilterOp::IsNull | FilterOp::IsNotNull => {
                            format!("{} {} ×", f.column, op_str)
                        }
                        _ => format!("{} {} {} ×", f.column, op_str, f.value),
                    };
                    if ui
                        .button(
                            egui::RichText::new(chip_text)
                                .color(palette.accent_selection)
                                .strong(),
                        )
                        .clicked()
                    {
                        remove_filter_idx = Some(idx);
                    }
                }

                if !active_filters.is_empty() && ui.small_button(tl!("Clear all")).clicked() {
                    clear_filters_action = true;
                }

                let builder_label = if self.filter_builder_open {
                    tl!("× Filter")
                } else {
                    tl!("+ Filter")
                };
                if ui.small_button(builder_label).clicked() {
                    self.filter_builder_open = !self.filter_builder_open;
                }
            });

            if self.filter_builder_open {
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("canvas_filter_col")
                        .selected_text(&self.filter_draft_col)
                        .width(130.0)
                        .show_ui(ui, |ui| {
                            for c in &col_names {
                                ui.selectable_value(&mut self.filter_draft_col, c.clone(), c);
                            }
                        });

                    let op_label = match self.filter_draft_op {
                        FilterOp::Eq => "=".to_string(),
                        FilterOp::Neq => "!=".to_string(),
                        FilterOp::Gt => ">".to_string(),
                        FilterOp::Gte => ">=".to_string(),
                        FilterOp::Lt => "<".to_string(),
                        FilterOp::Lte => "<=".to_string(),
                        FilterOp::Like => tl!("contains"),
                        FilterOp::IsNull => tl!("is null"),
                        FilterOp::IsNotNull => tl!("is not null"),
                    };
                    egui::ComboBox::from_id_salt("canvas_filter_op")
                        .selected_text(op_label)
                        .width(95.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.filter_draft_op,
                                FilterOp::Like,
                                tl!("contains"),
                            );
                            ui.selectable_value(&mut self.filter_draft_op, FilterOp::Eq, "=");
                            ui.selectable_value(&mut self.filter_draft_op, FilterOp::Neq, "!=");
                            ui.selectable_value(&mut self.filter_draft_op, FilterOp::Gt, ">");
                            ui.selectable_value(&mut self.filter_draft_op, FilterOp::Gte, ">=");
                            ui.selectable_value(&mut self.filter_draft_op, FilterOp::Lt, "<");
                            ui.selectable_value(&mut self.filter_draft_op, FilterOp::Lte, "<=");
                            ui.selectable_value(
                                &mut self.filter_draft_op,
                                FilterOp::IsNull,
                                tl!("is null"),
                            );
                            ui.selectable_value(
                                &mut self.filter_draft_op,
                                FilterOp::IsNotNull,
                                tl!("is not null"),
                            );
                        });

                    let needs_val =
                        !matches!(self.filter_draft_op, FilterOp::IsNull | FilterOp::IsNotNull);
                    if needs_val {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.filter_draft_val)
                                .hint_text(tl!("value..."))
                                .desired_width(140.0),
                        );
                    }

                    let enter_pressed = needs_val && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if (ui.button(tl!("Apply")).clicked() || enter_pressed)
                        && !self.filter_draft_col.is_empty()
                    {
                        let raw = self.filter_draft_val.trim();
                        let val = if self.filter_draft_op == FilterOp::Like {
                            if raw.contains('%') {
                                Value::String(raw.to_string())
                            } else {
                                Value::String(format!("%{raw}%"))
                            }
                        } else if let Ok(n) = raw.parse::<i64>() {
                            Value::Number(n.into())
                        } else if let Ok(f) = raw.parse::<f64>() {
                            serde_json::Number::from_f64(f)
                                .map(Value::Number)
                                .unwrap_or_else(|| Value::String(raw.to_string()))
                        } else {
                            Value::String(raw.to_string())
                        };
                        add_filter_action =
                            Some((self.filter_draft_col.clone(), self.filter_draft_op, val));
                        self.filter_draft_val.clear();
                        self.filter_builder_open = false;
                    }
                });
            }
        }

        if let Some((rel, is_rev)) = sprout_action {
            self.sprout_relation(&rel, is_rev);
        }
        if let Some(rel) = inline_action {
            self.inline_foreign_key(&rel);
        }
        if let Some(rel) = remove_sprout_action {
            self.remove_sprouted_relation(&rel);
        }
        if let Some(alias) = remove_inline_action {
            self.remove_inlined_lookup(&alias);
        }
        if let Some(alias) = remove_agg_alias {
            self.remove_canvas_aggregation(&alias);
        }
        if let Some(alias) = remove_formula_alias {
            self.remove_canvas_formula(&alias);
        }
        if let Some(idx) = remove_filter_idx {
            self.remove_canvas_filter(idx);
        }
        if clear_filters_action {
            self.clear_canvas_filters();
        }
        if let Some((col, op, val)) = add_filter_action {
            self.add_canvas_filter(col, op, val);
        }
    }

    pub(crate) fn canvas_sql_drawer(&mut self, ui: &mut egui::Ui) {
        let amber = Color32::from_rgb(245, 158, 11);
        let muted_gray = Color32::from_rgb(203, 213, 225);

        ui.separator();

        // SQL Drawer
        if self.canvas_show_sql_drawer {
            if let Some(ref res) = self.canvas_result {
                if let Some(sql) = res["result"]["compiled_sql"].as_str() {
                    egui::Frame::group(ui.style())
                        .fill(Color32::from_rgb(22, 24, 29))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.colored_label(
                                    amber,
                                    tl!("Compiled SQLite JSON Aggregation Query:"),
                                );
                                if let Some(lat) = self.canvas_latency_ms {
                                    ui.colored_label(
                                        muted_gray,
                                        tlf!("• Execution Latency: {lat}ms", "lat" => lat),
                                    );
                                }
                            });
                            egui::ScrollArea::vertical()
                                .max_height(100.0)
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::TextEdit::multiline(&mut sql.to_string())
                                            .font(egui::TextStyle::Monospace)
                                            .desired_width(f32::INFINITY),
                                    );
                                });
                        });
                    ui.separator();
                }
            }
        }
    }
}
