//! Relational canvas view.

use super::*;

impl DatabaseCraftGui {
    pub(super) fn view_canvas(&mut self, ui: &mut egui::Ui) {
        let emerald_bright = Color32::from_rgb(52, 211, 153);
        let sky_blue = Color32::from_rgb(56, 189, 248);
        let amber = Color32::from_rgb(245, 158, 11);
        let muted_gray = Color32::from_rgb(203, 213, 225);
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
                egui::RichText::new("Relational Canvas").strong(),
            );
            ui.separator();
            ui.label("Root:");
            ui.colored_label(
                palette.text_primary,
                egui::RichText::new(&current_table).strong(),
            );

            ui.add_space(8.0);
            ui.label("Filter:");
            ui.add(egui::TextEdit::singleline(&mut self.filter_text).desired_width(140.0));

            if ui.button("Fields & Joins").clicked() {
                self.canvas_field_selector_open = !self.canvas_field_selector_open;
            }

            if ui
                .button(if self.canvas_show_sql_drawer {
                    "Hide SQL"
                } else {
                    "View SQL"
                })
                .clicked()
            {
                self.canvas_show_sql_drawer = !self.canvas_show_sql_drawer;
            }

            if ui.button("↻ Reload").clicked() {
                self.run_canvas_query();
            }

            if !self.perspective_undo_stack.is_empty()
                && ui
                    .button(format!("↶ Undo ({})", self.perspective_undo_stack.len()))
                    .on_hover_text("Undo perspective change")
                    .clicked()
            {
                self.undo_perspective();
            }
            if !self.perspective_redo_stack.is_empty()
                && ui
                    .button(format!("↷ Redo ({})", self.perspective_redo_stack.len()))
                    .on_hover_text("Redo perspective change")
                    .clicked()
            {
                self.redo_perspective();
            }

            if ui.button("Save...").clicked() {
                if self.save_perspective_name.is_empty() {
                    self.save_perspective_name = format!("{current_table}_view");
                }
                self.save_perspective_open = !self.save_perspective_open;
            }

            ui.separator();
            ui.label("Density:");
            ui.selectable_value(&mut self.canvas_density, CanvasDensity::Compact, "Compact");
            ui.selectable_value(
                &mut self.canvas_density,
                CanvasDensity::Standard,
                "Standard",
            );
            ui.selectable_value(&mut self.canvas_density, CanvasDensity::Relaxed, "Relaxed");

            ui.separator();
            if !self.cell_undo_stack.is_empty()
                && ui
                    .button(format!("↩ Undo ({})", self.cell_undo_stack.len()))
                    .clicked()
            {
                self.undo_cell_mutation();
            }
            if !self.cell_redo_stack.is_empty()
                && ui
                    .button(format!("↪ Redo ({})", self.cell_redo_stack.len()))
                    .clicked()
            {
                self.redo_cell_mutation();
            }
            if !self.canvas_column_widths.is_empty() && ui.button("⇲ Reset Widths").clicked() {
                self.canvas_column_widths.clear();
            }
        });

        if self.save_perspective_open {
            ui.horizontal(|ui| {
                ui.colored_label(palette.accent_primary, "Save Perspective:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.save_perspective_name)
                        .hint_text("perspective name...")
                        .desired_width(180.0),
                );
                if ui.button("Save").clicked() && !self.save_perspective_name.trim().is_empty() {
                    let name = self.save_perspective_name.clone();
                    self.save_current_perspective(&name);
                    self.save_perspective_open = false;
                }
                if ui.button("Cancel").clicked() {
                    self.save_perspective_open = false;
                }
            });
        }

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
                ui.colored_label(palette.text_muted, "Relations:");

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
                            .button(format!("+ Inline: {}", r.relation_name))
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
                ui.colored_label(palette.text_muted, "Filters:");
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

                if !active_filters.is_empty() && ui.small_button("Clear all").clicked() {
                    clear_filters_action = true;
                }

                let builder_label = if self.filter_builder_open {
                    "× Filter"
                } else {
                    "+ Filter"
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
                        FilterOp::Eq => "=",
                        FilterOp::Neq => "!=",
                        FilterOp::Gt => ">",
                        FilterOp::Gte => ">=",
                        FilterOp::Lt => "<",
                        FilterOp::Lte => "<=",
                        FilterOp::Like => "contains",
                        FilterOp::IsNull => "is null",
                        FilterOp::IsNotNull => "is not null",
                    };
                    egui::ComboBox::from_id_salt("canvas_filter_op")
                        .selected_text(op_label)
                        .width(95.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.filter_draft_op,
                                FilterOp::Like,
                                "contains",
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
                                "is null",
                            );
                            ui.selectable_value(
                                &mut self.filter_draft_op,
                                FilterOp::IsNotNull,
                                "is not null",
                            );
                        });

                    let needs_val =
                        !matches!(self.filter_draft_op, FilterOp::IsNull | FilterOp::IsNotNull);
                    if needs_val {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.filter_draft_val)
                                .hint_text("value...")
                                .desired_width(140.0),
                        );
                    }

                    let enter_pressed = needs_val && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if (ui.button("Apply").clicked() || enter_pressed)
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
        ui.separator();

        // SQL Drawer
        if self.canvas_show_sql_drawer {
            if let Some(ref res) = self.canvas_result {
                if let Some(sql) = res["result"]["compiled_sql"].as_str() {
                    egui::Frame::group(ui.style())
                        .fill(Color32::from_rgb(22, 24, 29))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.colored_label(amber, "Compiled SQLite JSON Aggregation Query:");
                                if let Some(lat) = self.canvas_latency_ms {
                                    ui.colored_label(
                                        muted_gray,
                                        format!("• Execution Latency: {lat}ms"),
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

        // Render Canvas Data Cards
        if let Some(ref res) = self.canvas_result {
            if res["success"] == true {
                if let Some(data) = res["result"]["data"].as_array() {
                    let filter_lower = self.filter_text.trim().to_lowercase();
                    let filtered_records: Vec<&Value> = if filter_lower.is_empty() {
                        data.iter().collect()
                    } else {
                        data.iter()
                            .filter(|rec| rec.to_string().to_lowercase().contains(&filter_lower))
                            .collect()
                    };

                    let sprouted_count = self
                        .canvas_spec
                        .as_ref()
                        .map(|s| s.nested_relations.len())
                        .unwrap_or(0);
                    let rollup_count = self
                        .canvas_spec
                        .as_ref()
                        .map(|s| s.aggregations.len())
                        .unwrap_or(0);

                    let mut page_action: Option<i8> = None;
                    let mut page_size_action: Option<usize> = None;
                    ui.horizontal(|ui| {
                        ui.colored_label(
                            emerald_bright,
                            format!("Perspective: {} records", filtered_records.len()),
                        );
                        ui.colored_label(
                            sky_blue,
                            format!("• {sprouted_count} sprouted subqueries"),
                        );
                        ui.colored_label(amber, format!("• {rollup_count} rollups"));
                        if let Some(lat) = self.canvas_latency_ms {
                            ui.colored_label(muted_gray, format!("• {lat}ms"));
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let cur_limit = self
                                .canvas_spec
                                .as_ref()
                                .and_then(|s| s.limit)
                                .unwrap_or(50)
                                .max(1);
                            let cur_offset = self
                                .canvas_spec
                                .as_ref()
                                .and_then(|s| s.offset)
                                .unwrap_or(0);
                            let cur_page = (cur_offset / cur_limit) + 1;

                            if ui
                                .add_enabled(
                                    filtered_records.len() >= cur_limit,
                                    egui::Button::new("Next ›").small(),
                                )
                                .clicked()
                            {
                                page_action = Some(1);
                            }
                            ui.colored_label(muted_gray, format!("Page {cur_page}"));
                            if ui
                                .add_enabled(cur_offset > 0, egui::Button::new("‹ Prev").small())
                                .clicked()
                            {
                                page_action = Some(-1);
                            }
                            ui.separator();
                            for sz in [250usize, 100, 50, 25] {
                                if ui
                                    .selectable_label(cur_limit == sz, format!("{sz}"))
                                    .clicked()
                                {
                                    page_size_action = Some(sz);
                                }
                            }
                            ui.colored_label(muted_gray, "Rows:");
                        });
                    });

                    ui.add_space(2.0);

                    let density = self.canvas_density;
                    let font_size = density.font_size();
                    let pad = density.cell_padding();
                    let min_row_h = density.row_height();

                    // Extract visible root columns
                    let root_cols: Vec<String> = self
                        .canvas_spec
                        .as_ref()
                        .map(|s| {
                            s.columns
                                .iter()
                                .filter(|c| c.visible)
                                .map(|c| c.alias.clone().unwrap_or_else(|| c.name.clone()))
                                .collect()
                        })
                        .unwrap_or_default();

                    // Extract inlined lookups (Compact Joins)
                    let inlined_lookups = self
                        .canvas_spec
                        .as_ref()
                        .map(|s| s.inlined_lookups.clone())
                        .unwrap_or_default();

                    // Extract nested relations
                    let nested_rels = self
                        .canvas_spec
                        .as_ref()
                        .map(|s| s.nested_relations.clone())
                        .unwrap_or_default();

                    // Extract aggregations
                    let rollups = self
                        .canvas_spec
                        .as_ref()
                        .map(|s| s.aggregations.clone())
                        .unwrap_or_default();

                    // Extract calculated formula columns
                    let formulas = self
                        .canvas_spec
                        .as_ref()
                        .map(|s| s.formulas.clone())
                        .unwrap_or_default();

                    let pk_col = self
                        .store
                        .get_primary_key(&current_table)
                        .ok()
                        .flatten()
                        .unwrap_or_else(|| "id".to_string());

                    let mut commit_cell = false;
                    let mut cancel_cell = false;
                    let mut start_cell_edit: Option<(String, String, Value, String, String)> = None;
                    let mut toggle_sort_col: Option<String> = None;
                    let mut reorder_action: Option<(String, String, bool)> = None;
                    let mut resize_action: Option<(String, f32)> = None;
                    let mut reset_action: Option<String> = None;
                    let mut start_drag_col: Option<String> = None;
                    let mut update_drop_target: Option<Option<(String, bool)>> = None;
                    let mut clear_drag = false;
                    let mut hide_col_action: Option<String> = None;
                    let mut cell_filter_action: Option<(String, FilterOp, Value)> = None;
                    let mut header_sprout_action: Option<(String, bool)> = None;
                    let mut header_inline_action: Option<String> = None;

                    let mut col_widths_map = std::collections::HashMap::new();
                    for c in &root_cols {
                        col_widths_map.insert(c.clone(), self.get_column_width(c));
                    }
                    for l in &inlined_lookups {
                        col_widths_map.insert(l.alias.clone(), self.get_column_width(&l.alias));
                    }
                    for r in &nested_rels {
                        for c in &r.columns {
                            let k = format!(
                                "{}.{}",
                                r.relation_name,
                                c.alias.as_deref().unwrap_or(&c.name)
                            );
                            col_widths_map.insert(k.clone(), self.get_column_width(&k));
                        }
                    }
                    for a in &rollups {
                        col_widths_map.insert(a.alias.clone(), self.get_column_width(&a.alias));
                    }
                    for f in &formulas {
                        col_widths_map.insert(f.alias.clone(), self.get_column_width(&f.alias));
                    }

                    let sort_map: std::collections::HashMap<String, &'static str> = self
                        .canvas_spec
                        .as_ref()
                        .map(|s| {
                            s.sort
                                .iter()
                                .map(|si| {
                                    (
                                        si.column.to_lowercase(),
                                        if si.descending { " ▼" } else { " ▲" },
                                    )
                                })
                                .collect()
                        })
                        .unwrap_or_default();

                    let active_dragged_col = self.canvas_dragged_col.clone();
                    let active_drop_target = self.canvas_drop_target.clone();

                    let mut new_selected_cell: Option<(String, usize, String)> = None;
                    egui::ScrollArea::both().show(ui, |ui| {
                                // Outer container with hairline borders
                                egui::Frame::group(ui.style())
                                    .fill(palette.bg_canvas)
                                    .stroke(egui::Stroke::new(1.0, palette.border_hairline))
                                    .inner_margin(0.0)
                                    .show(ui, |ui| {
                                        // 1. TIER 1: Table Ownership Header Band
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing = Vec2::ZERO;

                                            // Root Table Header Box with 1-click + Rel menu
                                            let root_title = current_table.to_uppercase();
                                            egui::Frame::new()
                                                .fill(palette.tier1_root_bg)
                                                .stroke(egui::Stroke::new(
                                                    1.0,
                                                    palette.tier1_root_border,
                                                ))
                                                .inner_margin(egui::Margin::symmetric(10, 3))
                                                .show(ui, |ui| {
                                                    ui.horizontal(|ui| {
                                                        ui.strong(
                                                            egui::RichText::new(root_title)
                                                                .size(font_size + 1.0)
                                                                .color(palette.tier1_root_text),
                                                        );
                                                        if let Some(ref rels) = self.canvas_relations {
                                                            if !rels.reverse_relations.is_empty()
                                                                || !rels.forward_relations.is_empty()
                                                            {
                                                                ui.menu_button(
                                                                    egui::RichText::new("+")
                                                                        .color(palette.tier1_root_text)
                                                                        .strong(),
                                                                    |ui| {
                                                                        for r in &rels.reverse_relations {
                                                                            if ui.button(format!("Sprout {} (1:N)", r.relation_name)).clicked() {
                                                                                header_sprout_action = Some((r.relation_name.clone(), true));
                                                                                ui.close();
                                                                            }
                                                                        }
                                                                        for r in &rels.forward_relations {
                                                                            if ui.button(format!("Sprout {} (N:1)", r.relation_name)).clicked() {
                                                                                header_sprout_action = Some((r.relation_name.clone(), false));
                                                                                ui.close();
                                                                            }
                                                                            if ui.button(format!("Inline {} (N:1)", r.relation_name)).clicked() {
                                                                                header_inline_action = Some(r.relation_name.clone());
                                                                                ui.close();
                                                                            }
                                                                        }
                                                                    },
                                                                );
                                                            }
                                                        }
                                                    });
                                                });

                                            // Inlined Lookups Band
                                            if !inlined_lookups.is_empty() {
                                                egui::Frame::new()
                                                    .fill(palette.tier1_lookup_bg)
                                                    .stroke(egui::Stroke::new(
                                                        1.0,
                                                        palette.tier1_lookup_border,
                                                    ))
                                                    .inner_margin(egui::Margin::symmetric(12, 4))
                                                    .show(ui, |ui| {
                                                        ui.strong(
                                                            egui::RichText::new(format!(
                                                                "{} INLINED",
                                                                inlined_lookups.len()
                                                            ))
                                                            .size(font_size + 1.0)
                                                            .color(palette.tier1_lookup_text),
                                                        );
                                                    });
                                            }

                                            // Nested Subquery Bands
                                            for rel in &nested_rels {
                                                let sub_title = format!(
                                                    "▸ {}",
                                                    rel.relation_name.to_uppercase()
                                                );
                                                egui::Frame::new()
                                                    .fill(palette.tier1_sub_bg)
                                                    .stroke(egui::Stroke::new(
                                                        1.0,
                                                        palette.tier1_sub_border,
                                                    ))
                                                    .inner_margin(egui::Margin::symmetric(12, 4))
                                                    .show(ui, |ui| {
                                                        ui.strong(
                                                            egui::RichText::new(sub_title)
                                                                .size(font_size + 1.0)
                                                                .color(palette.tier1_sub_text),
                                                        );
                                                    });
                                            }

                                            // Rollups Band
                                            if !rollups.is_empty() {
                                                egui::Frame::new()
                                                    .fill(palette.tier1_rollup_bg)
                                                    .stroke(egui::Stroke::new(
                                                        1.0,
                                                        palette.tier1_rollup_border,
                                                    ))
                                                    .inner_margin(egui::Margin::symmetric(12, 4))
                                                    .show(ui, |ui| {
                                                        ui.strong(
                                                            egui::RichText::new("∑ ROLLUPS")
                                                                .size(font_size + 1.0)
                                                                .color(palette.tier1_rollup_text),
                                                        );
                                                    });
                                            }

                                            // Formulas Band
                                            if !formulas.is_empty() {
                                                egui::Frame::new()
                                                    .fill(palette.tier1_lookup_bg)
                                                    .stroke(egui::Stroke::new(
                                                        1.0,
                                                        palette.tier1_lookup_border,
                                                    ))
                                                    .inner_margin(egui::Margin::symmetric(12, 4))
                                                    .show(ui, |ui| {
                                                        ui.strong(
                                                            egui::RichText::new("fx FORMULAS")
                                                                .size(font_size + 1.0)
                                                                .color(palette.tier1_lookup_text),
                                                        );
                                                    });
                                            }
                                        });

                                        let header_h = min_row_h + 4.0;
                                        let pointer_released = ui.input(|i| i.pointer.any_released());
                                        let current_pointer_pos = ui.input(|i| i.pointer.hover_pos());

                                        // 2. TIER 2: Column Headers
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing = Vec2::ZERO;

                                            let header_bg = palette.bg_header;
                                            let border_stroke = egui::Stroke::new(
                                                1.0,
                                                palette.border_hairline,
                                            );

                                            // Row index column header
                                            let idx_w = 38.0;
                                            egui::Frame::new()
                                                .fill(header_bg)
                                                .stroke(border_stroke)
                                                .inner_margin(egui::Margin::symmetric(6, 4))
                                                .show(ui, |ui| {
                                                    ui.set_width(idx_w);
                                                    ui.set_height(header_h);
                                                    ui.colored_label(palette.text_muted, "#");
                                                });

                                            // Root table column headers with interactive sorting, resizing, and drag-and-drop reordering
                                            for col in &root_cols {
                                                let col_width = col_widths_map.get(col).copied().unwrap_or(135.0);
                                                let is_dragged = active_dragged_col.as_deref() == Some(col.as_str());
                                                let sort_icon = sort_map.get(&col.to_lowercase()).copied().unwrap_or("");

                                                let bg_col = if is_dragged {
                                                    palette.bg_header_drag
                                                } else {
                                                    header_bg
                                                };

                                                // Column Header Box
                                                let (header_rect, header_resp) = ui.allocate_exact_size(
                                                    Vec2::new(col_width, header_h),
                                                    egui::Sense::click_and_drag(),
                                                );

                                                if let Some(ref dragged) = active_dragged_col {
                                                    if dragged != col && header_resp.hovered() {
                                                        let is_after = current_pointer_pos
                                                            .map(|p| p.x > header_rect.center().x)
                                                            .unwrap_or(false);
                                                        update_drop_target = Some(Some((col.clone(), is_after)));
                                                    }
                                                }

                                                if header_resp.drag_started() {
                                                    start_drag_col = Some(col.clone());
                                                }

                                                if header_resp.dragged() {
                                                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                                                }

                                                if header_resp.clicked() && !header_resp.dragged() {
                                                    toggle_sort_col = Some(col.clone());
                                                }
                                                header_resp.context_menu(|ui| {
                                                    if ui.button("Toggle Sort").clicked() {
                                                        toggle_sort_col = Some(col.clone());
                                                        ui.close();
                                                    }
                                                    if ui.button("Hide Column").clicked() {
                                                        hide_col_action = Some(col.clone());
                                                        ui.close();
                                                    }
                                                    if ui.button("Reset Width").clicked() {
                                                        reset_action = Some(col.clone());
                                                        ui.close();
                                                    }
                                                });

                                                ui.painter().rect_filled(header_rect, 0.0, bg_col);
                                                ui.painter().rect_stroke(
                                                    header_rect,
                                                    0.0,
                                                    border_stroke,
                                                    egui::StrokeKind::Inside,
                                                );

                                                let label_color = if is_dragged {
                                                    palette.accent_selection
                                                } else {
                                                    palette.text_header
                                                };
                                                let header_label = format!("{}{sort_icon}", col.to_uppercase());
                                                ui.painter().text(
                                                    header_rect.center(),
                                                    egui::Align2::CENTER_CENTER,
                                                    header_label,
                                                    egui::FontId::proportional(font_size),
                                                    label_color,
                                                );

                                                // Drop target indicator line
                                                if let Some((ref target, is_after)) = active_drop_target {
                                                    if target == col {
                                                        let drop_x = if is_after {
                                                            header_rect.right()
                                                        } else {
                                                            header_rect.left()
                                                        };
                                                        ui.painter().vline(
                                                            drop_x,
                                                            header_rect.y_range(),
                                                            egui::Stroke::new(3.0, palette.accent_selection),
                                                        );
                                                    }
                                                }

                                                // Column Resize Handle
                                                let (resize_rect, resize_resp) = ui.allocate_exact_size(
                                                    Vec2::new(6.0, header_h),
                                                    egui::Sense::click_and_drag(),
                                                );
                                                if resize_resp.hovered() || resize_resp.dragged() {
                                                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeColumn);
                                                }
                                                if resize_resp.dragged() {
                                                    let delta = resize_resp.drag_delta().x;
                                                    resize_action = Some((col.clone(), col_width + delta));
                                                }
                                                if resize_resp.double_clicked() {
                                                    reset_action = Some(col.clone());
                                                }
                                                let divider_col = if resize_resp.dragged() {
                                                    palette.accent_selection
                                                } else if resize_resp.hovered() {
                                                    palette.accent_primary
                                                } else {
                                                    palette.border_hairline
                                                };
                                                ui.painter().vline(
                                                    resize_rect.center().x,
                                                    resize_rect.y_range(),
                                                    egui::Stroke::new(
                                                        if resize_resp.hovered() || resize_resp.dragged() { 2.0 } else { 1.0 },
                                                        divider_col,
                                                    ),
                                                );
                                            }

                                            // Inlined lookups column headers
                                            for lookup in &inlined_lookups {
                                                let col_width = col_widths_map.get(&lookup.alias).copied().unwrap_or(135.0);
                                                let (header_rect, _) = ui.allocate_exact_size(
                                                    Vec2::new(col_width, header_h),
                                                    egui::Sense::hover(),
                                                );
                                                ui.painter().rect_filled(header_rect, 0.0, palette.tier2_lookup_bg);
                                                ui.painter().rect_stroke(
                                                    header_rect,
                                                    0.0,
                                                    border_stroke,
                                                    egui::StrokeKind::Inside,
                                                );
                                                ui.painter().text(
                                                    header_rect.center(),
                                                    egui::Align2::CENTER_CENTER,
                                                    lookup.alias.to_uppercase(),
                                                    egui::FontId::proportional(font_size),
                                                    palette.tier1_lookup_text,
                                                );

                                                // Resize handle for inlined lookup
                                                let (resize_rect, resize_resp) = ui.allocate_exact_size(
                                                    Vec2::new(6.0, header_h),
                                                    egui::Sense::click_and_drag(),
                                                );
                                                if resize_resp.hovered() || resize_resp.dragged() {
                                                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeColumn);
                                                }
                                                if resize_resp.dragged() {
                                                    let delta = resize_resp.drag_delta().x;
                                                    resize_action = Some((lookup.alias.clone(), col_width + delta));
                                                }
                                                if resize_resp.double_clicked() {
                                                    reset_action = Some(lookup.alias.clone());
                                                }
                                                let div_col = if resize_resp.dragged() {
                                                    palette.accent_selection
                                                } else if resize_resp.hovered() {
                                                    palette.tier1_lookup_text
                                                } else {
                                                    palette.border_hairline
                                                };
                                                ui.painter().vline(
                                                    resize_rect.center().x,
                                                    resize_rect.y_range(),
                                                    egui::Stroke::new(
                                                        if resize_resp.hovered() || resize_resp.dragged() { 2.0 } else { 1.0 },
                                                        div_col,
                                                    ),
                                                );
                                            }

                                            // Subquery column headers
                                            for rel in &nested_rels {
                                                let (sub_idx_rect, _) = ui.allocate_exact_size(
                                                    Vec2::new(38.0, header_h),
                                                    egui::Sense::hover(),
                                                );
                                                ui.painter().rect_filled(sub_idx_rect, 0.0, palette.tier2_sub_bg);
                                                ui.painter().rect_stroke(sub_idx_rect, 0.0, border_stroke, egui::StrokeKind::Inside);
                                                ui.painter().text(
                                                    sub_idx_rect.center(),
                                                    egui::Align2::CENTER_CENTER,
                                                    "#",
                                                    egui::FontId::proportional(font_size),
                                                    palette.text_muted,
                                                );

                                                for c in &rel.columns {
                                                    if !c.visible {
                                                        continue;
                                                    }
                                                    let col_name = c.alias.as_deref().unwrap_or(&c.name);
                                                    let sub_key = format!("{}.{}", rel.relation_name, col_name);
                                                    let col_width = col_widths_map.get(&sub_key).copied().unwrap_or(135.0);

                                                    let (header_rect, _) = ui.allocate_exact_size(
                                                        Vec2::new(col_width, header_h),
                                                        egui::Sense::hover(),
                                                    );
                                                    ui.painter().rect_filled(header_rect, 0.0, palette.tier2_sub_bg);
                                                    ui.painter().rect_stroke(header_rect, 0.0, border_stroke, egui::StrokeKind::Inside);
                                                    ui.painter().text(
                                                        header_rect.center(),
                                                        egui::Align2::CENTER_CENTER,
                                                        col_name.to_uppercase(),
                                                        egui::FontId::proportional(font_size),
                                                        palette.tier1_sub_text,
                                                    );

                                                    // Resize handle
                                                    let (resize_rect, resize_resp) = ui.allocate_exact_size(
                                                        Vec2::new(6.0, header_h),
                                                        egui::Sense::click_and_drag(),
                                                    );
                                                    if resize_resp.hovered() || resize_resp.dragged() {
                                                        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeColumn);
                                                    }
                                                    if resize_resp.dragged() {
                                                        let delta = resize_resp.drag_delta().x;
                                                        resize_action = Some((sub_key.clone(), col_width + delta));
                                                    }
                                                    if resize_resp.double_clicked() {
                                                        reset_action = Some(sub_key.clone());
                                                    }
                                                    let div_col = if resize_resp.dragged() {
                                                        palette.accent_selection
                                                    } else if resize_resp.hovered() {
                                                        palette.tier1_sub_text
                                                    } else {
                                                        palette.border_hairline
                                                    };
                                                    ui.painter().vline(
                                                        resize_rect.center().x,
                                                        resize_rect.y_range(),
                                                        egui::Stroke::new(
                                                            if resize_resp.hovered() || resize_resp.dragged() { 2.0 } else { 1.0 },
                                                            div_col,
                                                        ),
                                                    );
                                                }
                                            }

                                            // Rollup column headers
                                            for agg in &rollups {
                                                let col_width = col_widths_map.get(&agg.alias).copied().unwrap_or(135.0);
                                                let (header_rect, _) = ui.allocate_exact_size(
                                                    Vec2::new(col_width, header_h),
                                                    egui::Sense::hover(),
                                                );
                                                ui.painter().rect_filled(header_rect, 0.0, palette.tier2_rollup_bg);
                                                ui.painter().rect_stroke(header_rect, 0.0, border_stroke, egui::StrokeKind::Inside);
                                                ui.painter().text(
                                                    header_rect.center(),
                                                    egui::Align2::CENTER_CENTER,
                                                    format!("∑ {}", agg.alias.to_uppercase()),
                                                    egui::FontId::proportional(font_size),
                                                    palette.tier1_rollup_text,
                                                );

                                                // Resize handle
                                                let (resize_rect, resize_resp) = ui.allocate_exact_size(
                                                    Vec2::new(6.0, header_h),
                                                    egui::Sense::click_and_drag(),
                                                );
                                                if resize_resp.hovered() || resize_resp.dragged() {
                                                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeColumn);
                                                }
                                                if resize_resp.dragged() {
                                                    let delta = resize_resp.drag_delta().x;
                                                    resize_action = Some((agg.alias.clone(), col_width + delta));
                                                }
                                                if resize_resp.double_clicked() {
                                                    reset_action = Some(agg.alias.clone());
                                                }
                                                let div_col = if resize_resp.dragged() {
                                                    palette.accent_selection
                                                } else if resize_resp.hovered() {
                                                    palette.tier1_rollup_text
                                                } else {
                                                    palette.border_hairline
                                                };
                                                ui.painter().vline(
                                                    resize_rect.center().x,
                                                    resize_rect.y_range(),
                                                    egui::Stroke::new(
                                                        if resize_resp.hovered() || resize_resp.dragged() { 2.0 } else { 1.0 },
                                                        div_col,
                                                    ),
                                                );
                                            }

                                            // Formula column headers
                                            for formula in &formulas {
                                                let col_width = col_widths_map.get(&formula.alias).copied().unwrap_or(135.0);
                                                let (header_rect, _) = ui.allocate_exact_size(
                                                    Vec2::new(col_width + 6.0, header_h),
                                                    egui::Sense::hover(),
                                                );
                                                ui.painter().rect_filled(header_rect, 0.0, palette.tier2_lookup_bg);
                                                ui.painter().rect_stroke(header_rect, 0.0, border_stroke, egui::StrokeKind::Inside);
                                                ui.painter().text(
                                                    header_rect.center(),
                                                    egui::Align2::CENTER_CENTER,
                                                    format!("fx {}", formula.alias.to_uppercase()),
                                                    egui::FontId::proportional(font_size),
                                                    palette.tier1_lookup_text,
                                                );
                                            }
                                        });

                                        // Drag-and-drop finalizing
                                        if pointer_released {
                                            if let (Some(ref dragged), Some((ref target, is_after))) =
                                                (&active_dragged_col, &active_drop_target)
                                            {
                                                if dragged != target {
                                                    reorder_action = Some((dragged.clone(), target.clone(), *is_after));
                                                }
                                            }
                                            clear_drag = true;
                                        }

                                        if let Some(ref dragged) = active_dragged_col {
                                            let tooltip_pos = current_pointer_pos.unwrap_or(egui::pos2(120.0, 120.0)) + Vec2::new(14.0, 14.0);
                                            egui::Area::new(ui.make_persistent_id("col_drag_tooltip"))
                                                .order(egui::Order::Tooltip)
                                                .fixed_pos(tooltip_pos)
                                                .show(ui.ctx(), |ui| {
                                                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                                                        ui.horizontal(|ui| {
                                                            ui.colored_label(Color32::from_rgb(148, 163, 184), "⇄ Reordering Column:");
                                                            ui.colored_label(sky_blue, egui::RichText::new(dragged).strong());
                                                        });
                                                    });
                                                });
                                        }

                                        // 3. CONTINUOUS ROW BLOCKS
                                        for (row_idx, record) in filtered_records.iter().enumerate()
                                        {
                                            if let Some(obj) = record.as_object() {
                                                let row_bg = if row_idx % 2 == 0 {
                                                    palette.bg_canvas
                                                } else {
                                                    palette.bg_zebra
                                                };
                                                let border_stroke = egui::Stroke::new(
                                                    1.0,
                                                    palette.border_hairline,
                                                );
                                                let parent_sep_stroke = egui::Stroke::new(
                                                    1.0,
                                                    palette.border_parent_sep,
                                                );

                                                egui::Frame::new()
                                                    .fill(row_bg)
                                                    .stroke(parent_sep_stroke)
                                                    .show(ui, |ui| {
                                                        ui.horizontal(|ui| {
                                                            ui.spacing_mut().item_spacing =
                                                                Vec2::ZERO;
                                                            ui.spacing_mut().interact_size.y =
                                                                min_row_h;

                                                            // Row number gutter
                                                            egui::Frame::new()
                                                                .fill(palette.bg_header)
                                                                .stroke(border_stroke)
                                                                .inner_margin(
                                                                    egui::Margin::symmetric(
                                                                        6, pad.1,
                                                                    ),
                                                                )
                                                                .show(ui, |ui| {
                                                                    ui.set_width(38.0);
                                                                    ui.colored_label(
                                                                        palette.text_muted,
                                                                        format!("{}", row_idx + 1),
                                                                    );
                                                                });

                                                            // Root columns with interactive cell editing & selection ring
                                                            let row_pk_val = obj
                                                                .get(&pk_col)
                                                                .cloned()
                                                                .unwrap_or(Value::Number(
                                                                    (row_idx as i64).into(),
                                                                ));

                                                            for col in &root_cols {
                                                                let col_width = col_widths_map.get(col).copied().unwrap_or(135.0);
                                                                let cell_total_w = col_width + 6.0;
                                                                let val = obj
                                                                    .get(col)
                                                                    .unwrap_or(&Value::Null);

                                                                let is_selected_cell = self
                                                                    .selected_cell
                                                                    .as_ref()
                                                                    .is_some_and(|(t, r, c)| {
                                                                        t == &current_table
                                                                            && *r == row_idx
                                                                            && c == col
                                                                    });

                                                                let is_editing = self
                                                                    .active_cell_edit
                                                                    .as_ref()
                                                                    .is_some_and(|e| {
                                                                        e.table == current_table
                                                                            && e.pk_val
                                                                                == row_pk_val
                                                                            && e.col == *col
                                                                    });

                                                                let cell_stroke = if is_selected_cell || is_editing {
                                                                    egui::Stroke::new(2.0, palette.accent_selection)
                                                                } else {
                                                                    border_stroke
                                                                };

                                                                egui::Frame::new()
                                                                    .stroke(cell_stroke)
                                                                    .inner_margin(
                                                                        egui::Margin::symmetric(
                                                                            pad.0, pad.1,
                                                                        ),
                                                                    )
                                                                    .show(ui, |ui| {
                                                                        ui.set_width(cell_total_w - (pad.0 as f32 * 2.0));
                                                                        if is_editing {
                                                                            ui.horizontal(|ui| {
                                                                                if let Some(
                                                                                    ref mut edit,
                                                                                ) = self
                                                                                    .active_cell_edit
                                                                                {
                                                                                    let text_resp = ui.add(
                                                                                        egui::TextEdit::singleline(
                                                                                            &mut edit.edit_str,
                                                                                        )
                                                                                        .desired_width(col_width - 45.0),
                                                                                    );
                                                                                    if text_resp.lost_focus()
                                                                                        && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                                                                    {
                                                                                        commit_cell = true;
                                                                                    }
                                                                                }
                                                                                if ui.button("✓").clicked() {
                                                                                    commit_cell = true;
                                                                                }
                                                                                if ui.button("×").clicked() {
                                                                                    cancel_cell = true;
                                                                                }
                                                                            });
                                                                        } else {
                                                                            let cell_resp = ui.scope(|ui| {
                                                                                render_formatted_cell(
                                                                                    ui, col, val, density, &palette,
                                                                                );
                                                                            }).response;

                                                                            if cell_resp.clicked() {
                                                                                new_selected_cell = Some((
                                                                                    current_table.clone(),
                                                                                    row_idx,
                                                                                    col.clone(),
                                                                                ));
                                                                            }

                                                                            if cell_resp.double_clicked() {
                                                                                let val_str = match val {
                                                                                    Value::String(s) => s.clone(),
                                                                                    Value::Null => "".to_string(),
                                                                                    _ => val.to_string(),
                                                                                };
                                                                                start_cell_edit = Some((
                                                                                    current_table.clone(),
                                                                                    pk_col.clone(),
                                                                                    row_pk_val.clone(),
                                                                                    col.clone(),
                                                                                    val_str,
                                                                                ));
                                                                            }

                                                                            cell_resp.context_menu(|ui| {
                                                                                if val.is_null() {
                                                                                    if ui.button(format!("Filter: {col} IS NULL")).clicked() {
                                                                                        cell_filter_action = Some((col.clone(), FilterOp::IsNull, Value::Null));
                                                                                        ui.close();
                                                                                    }
                                                                                    if ui.button(format!("Filter: {col} IS NOT NULL")).clicked() {
                                                                                        cell_filter_action = Some((col.clone(), FilterOp::IsNotNull, Value::Null));
                                                                                        ui.close();
                                                                                    }
                                                                                } else {
                                                                                    let preview = match val {
                                                                                        Value::String(s) => s.clone(),
                                                                                        _ => val.to_string(),
                                                                                    };
                                                                                    if ui.button(format!("Filter: {col} = {preview}")).clicked() {
                                                                                        cell_filter_action = Some((col.clone(), FilterOp::Eq, val.clone()));
                                                                                        ui.close();
                                                                                    }
                                                                                    if ui.button(format!("Filter: {col} != {preview}")).clicked() {
                                                                                        cell_filter_action = Some((col.clone(), FilterOp::Neq, val.clone()));
                                                                                        ui.close();
                                                                                    }
                                                                                    if ui.button("Copy Value").clicked() {
                                                                                        ui.ctx().copy_text(preview);
                                                                                        ui.close();
                                                                                    }
                                                                                }
                                                                                ui.separator();
                                                                                if ui.button("Edit Cell").clicked() {
                                                                                    let val_str = match val {
                                                                                        Value::String(s) => s.clone(),
                                                                                        Value::Null => "".to_string(),
                                                                                        _ => val.to_string(),
                                                                                    };
                                                                                    start_cell_edit = Some((
                                                                                        current_table.clone(),
                                                                                        pk_col.clone(),
                                                                                        row_pk_val.clone(),
                                                                                        col.clone(),
                                                                                        val_str,
                                                                                    ));
                                                                                    ui.close();
                                                                                }
                                                                            });
                                                                        }
                                                                    });
                                                            }

                                                            // Inlined lookups (Compact Joins)
                                                            for lookup in &inlined_lookups {
                                                                let col_width = col_widths_map.get(&lookup.alias).copied().unwrap_or(135.0);
                                                                let cell_total_w = col_width + 6.0;
                                                                let val = obj
                                                                    .get(&lookup.alias)
                                                                    .unwrap_or(&Value::Null);
                                                                egui::Frame::new()
                                                                    .stroke(border_stroke)
                                                                    .inner_margin(
                                                                        egui::Margin::symmetric(
                                                                            pad.0, pad.1,
                                                                        ),
                                                                    )
                                                                    .show(ui, |ui| {
                                                                        ui.set_width(cell_total_w - (pad.0 as f32 * 2.0));
                                                                        render_formatted_cell(
                                                                            ui,
                                                                            &lookup.alias,
                                                                            val,
                                                                            density,
                                                                            &palette,
                                                                        );
                                                                    });
                                                            }

                                                            // Sprouted subquery tables
                                                            for rel in &nested_rels {
                                                                let sub_val = obj
                                                                    .get(&rel.relation_name)
                                                                    .unwrap_or(&Value::Null);
                                                                let sub_rows = sub_val.as_array();

                                                                if let Some(rows) = sub_rows {
                                                                    if rows.is_empty() {
                                                                        egui::Frame::new()
                                                                            .stroke(border_stroke)
                                                                            .inner_margin(
                                                                                egui::Margin::symmetric(
                                                                                    pad.0, pad.1,
                                                                                ),
                                                                            )
                                                                            .show(ui, |ui| {
                                                                                ui.colored_label(
                                                                                    palette.text_muted,
                                                                                    "(empty)",
                                                                                );
                                                                            });
                                                                    } else {
                                                                        // Render nested aligned sub-table with hairline borders
                                                                        ui.vertical(|ui| {
                                                                            ui.spacing_mut()
                                                                                .item_spacing =
                                                                                Vec2::ZERO;
                                                                            for (c_idx, c_row) in
                                                                                rows.iter()
                                                                                    .enumerate()
                                                                            {
                                                                                let sub_row_bg = if c_idx
                                                                                    % 2
                                                                                    == 0
                                                                                {
                                                                                    palette.bg_sub_even
                                                                                } else {
                                                                                    palette.bg_sub_odd
                                                                                };
                                                                                egui::Frame::new()
                                                                                    .fill(
                                                                                        sub_row_bg,
                                                                                    )
                                                                                    .stroke(
                                                                                        border_stroke,
                                                                                    )
                                                                                    .show(
                                                                                        ui,
                                                                                        |ui| {
                                                                                            ui.horizontal(|ui| {
                                                                                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                                                                                    // Sub-index
                                                                                    egui::Frame::new()
                                                                                        .stroke(border_stroke)
                                                                                        .inner_margin(egui::Margin::symmetric(6, pad.1))
                                                                                        .show(ui, |ui| {
                                                                                            ui.set_width(38.0);
                                                                                            ui.colored_label(palette.text_muted, format!("{}.", c_idx + 1));
                                                                                        });

                                                                                    if let Some(c_obj) = c_row.as_object() {
                                                                                        for c in &rel.columns {
                                                                                            if !c.visible {
                                                                                                continue;
                                                                                            }
                                                                                            let key = c.alias.as_deref().unwrap_or(&c.name);
                                                                                            let sub_key = format!("{}.{}", rel.relation_name, key);
                                                                                            let col_width = col_widths_map.get(&sub_key).copied().unwrap_or(135.0);
                                                                                            let cell_total_w = col_width + 6.0;
                                                                                            let val = c_obj.get(key).unwrap_or(&Value::Null);
                                                                                            egui::Frame::new()
                                                                                                .stroke(border_stroke)
                                                                                                .inner_margin(egui::Margin::symmetric(pad.0, pad.1))
                                                                                                .show(ui, |ui| {
                                                                                                    ui.set_width(cell_total_w - (pad.0 as f32 * 2.0));
                                                                                                    render_formatted_cell(ui, &c.name, val, density, &palette);
                                                                                                });
                                                                                        }
                                                                                    }
                                                                                });
                                                                                        },
                                                                                    );
                                                                            }
                                                                        });
                                                                    }
                                                                } else {
                                                                    egui::Frame::new()
                                                                        .stroke(border_stroke)
                                                                        .inner_margin(
                                                                            egui::Margin::symmetric(
                                                                                pad.0, pad.1,
                                                                            ),
                                                                        )
                                                                        .show(ui, |ui| {
                                                                            ui.colored_label(
                                                                                palette.text_muted, "null",
                                                                            );
                                                                        });
                                                                }
                                                            }

                                                            // Inline Rollups
                                                            for agg in &rollups {
                                                                let col_width = col_widths_map.get(&agg.alias).copied().unwrap_or(135.0);
                                                                let cell_total_w = col_width + 6.0;
                                                                let val = obj
                                                                    .get(&agg.alias)
                                                                    .unwrap_or(&Value::Null);
                                                                egui::Frame::new()
                                                                    .stroke(border_stroke)
                                                                    .inner_margin(
                                                                        egui::Margin::symmetric(
                                                                            pad.0, pad.1,
                                                                        ),
                                                                    )
                                                                    .show(ui, |ui| {
                                                                        ui.set_width(cell_total_w - (pad.0 as f32 * 2.0));
                                                                        if let Some(n) =
                                                                            val.as_f64()
                                                                        {
                                                                            let formatted = if agg
                                                                                .func
                                                                                == AggFunc::Sum
                                                                                && (agg
                                                                                    .target_col
                                                                                    .contains(
                                                                                        "price",
                                                                                    )
                                                                                    || agg
                                                                                        .target_col
                                                                                        .contains(
                                                                                            "freight",
                                                                                        )
                                                                                    || agg
                                                                                        .target_col
                                                                                        .contains(
                                                                                            "total",
                                                                                        )) {
                                                                                format_currency(n)
                                                                            } else {
                                                                                format!("{n}")
                                                                            };
                                                                            let font_id =
                                                                                egui::FontId::new(
                                                                                    font_size,
                                                                                    egui::FontFamily::Monospace,
                                                                                );
                                                                            ui.label(
                                                                                egui::RichText::new(
                                                                                    formatted,
                                                                                )
                                                                                .font(font_id)
                                                                                .color(amber)
                                                                                .strong(),
                                                                            );
                                                                        } else {
                                                                            ui.label(
                                                                                egui::RichText::new(
                                                                                    val.to_string(),
                                                                                )
                                                                                .size(font_size)
                                                                                .color(amber),
                                                                            );
                                                                        }
                                                                    });
                                                            }

                                                            // Calculated Formula Columns
                                                            for formula in &formulas {
                                                                let col_width = col_widths_map.get(&formula.alias).copied().unwrap_or(135.0);
                                                                let cell_total_w = col_width + 6.0;
                                                                let val = obj
                                                                    .get(&formula.alias)
                                                                    .unwrap_or(&Value::Null);
                                                                egui::Frame::new()
                                                                    .stroke(border_stroke)
                                                                    .inner_margin(
                                                                        egui::Margin::symmetric(
                                                                            pad.0, pad.1,
                                                                        ),
                                                                    )
                                                                    .show(ui, |ui| {
                                                                        ui.set_width(cell_total_w - (pad.0 as f32 * 2.0));
                                                                        render_formatted_cell(
                                                                            ui,
                                                                            &formula.alias,
                                                                            val,
                                                                            density,
                                                                            &palette,
                                                                        );
                                                                    });
                                                            }
                                                        });
                                                    });
                                            }
                                        }
                                    });
                            });

                    if let Some(cell) = new_selected_cell {
                        self.selected_cell = Some(cell);
                    }
                    if commit_cell {
                        self.commit_cell_edit();
                    }
                    if cancel_cell {
                        self.cancel_cell_edit();
                    }
                    if let Some((table, pk_col, pk_val, col, val_str)) = start_cell_edit {
                        self.active_cell_edit = Some(ActiveCellEdit {
                            table,
                            pk_col,
                            pk_val,
                            col,
                            initial_str: val_str.clone(),
                            edit_str: val_str,
                        });
                    }
                    if let Some(col) = toggle_sort_col {
                        self.toggle_canvas_sort(&col);
                    }
                    if let Some((from, to, drop_after)) = reorder_action {
                        self.reorder_canvas_column(&from, &to, drop_after);
                    }
                    if let Some((col, new_w)) = resize_action {
                        self.set_column_width(&col, new_w);
                    }
                    if let Some(col) = reset_action {
                        self.canvas_column_widths.remove(&col);
                        if let Some(ref mut spec) = self.canvas_spec {
                            spec.set_column_width(&col, 135);
                        }
                    }
                    if let Some(col) = start_drag_col {
                        self.canvas_dragged_col = Some(col);
                    }
                    if let Some(target) = update_drop_target {
                        self.canvas_drop_target = target;
                    }
                    if clear_drag {
                        self.canvas_dragged_col = None;
                        self.canvas_drop_target = None;
                    }
                    if let Some(col) = hide_col_action {
                        self.set_column_visibility(&col, false);
                    }
                    if let Some((col, op, val)) = cell_filter_action {
                        self.add_canvas_filter(col, op, val);
                    }
                    if let Some((rel, is_rev)) = header_sprout_action {
                        self.sprout_relation(&rel, is_rev);
                    }
                    if let Some(rel) = header_inline_action {
                        self.inline_foreign_key(&rel);
                    }
                    if let Some(sz) = page_size_action {
                        self.set_canvas_page_size(sz);
                    }
                    match page_action {
                        Some(1) => self.next_canvas_page(),
                        Some(-1) => self.prev_canvas_page(),
                        _ => {}
                    }
                }
            } else {
                ui.colored_label(
                    Color32::RED,
                    format!(
                        "Canvas Error: {}",
                        res["error"].as_str().unwrap_or("Unknown")
                    ),
                );
            }
        } else {
            ui.label(
                "Select a table from the left navigation rail to initialize the Relational Canvas.",
            );
        }

        // Field Selector Modal Palette Window
        if self.canvas_field_selector_open {
            let mut is_open = true;
            egui::Window::new("Fields & Joins")
                .open(&mut is_open)
                .default_width(390.0)
                .show(ui.ctx(), |ui| {
                    ui.horizontal(|ui| {
                        ui.strong("Root Table Columns");
                        if ui.small_button("Show All").clicked() {
                            if let Some(ref mut spec) = self.canvas_spec {
                                for c in &mut spec.columns {
                                    c.visible = true;
                                }
                            }
                        }
                        if ui.small_button("Hide All").clicked() {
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
                            ui.strong("Nested Relation Columns");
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
                    ui.strong("Add Inline Rollup Metric:");
                    ui.horizontal(|ui| {
                        ui.label("Target Col:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.canvas_rollup_col)
                                .desired_width(70.0),
                        );

                        ui.label("Func:");
                        ui.selectable_value(&mut self.canvas_rollup_func, AggFunc::Sum, "SUM");
                        ui.selectable_value(&mut self.canvas_rollup_func, AggFunc::Count, "COUNT");
                        ui.selectable_value(&mut self.canvas_rollup_func, AggFunc::Avg, "AVG");
                        ui.selectable_value(&mut self.canvas_rollup_func, AggFunc::Min, "MIN");
                        ui.selectable_value(&mut self.canvas_rollup_func, AggFunc::Max, "MAX");

                        ui.label("Alias:");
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

                    if ui.button("+ Add Rollup").clicked() {
                        let col = self.canvas_rollup_col.clone();
                        let func = self.canvas_rollup_func;
                        let alias = self.canvas_rollup_alias.clone();
                        self.add_canvas_aggregation(target_relation, col, func, alias);
                    }

                    ui.separator();
                    ui.strong("Add Calculated Formula Column (fx):");
                    ui.horizontal(|ui| {
                        ui.label("Alias:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.formula_draft_alias)
                                .desired_width(90.0),
                        );
                        ui.label("Expr:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.formula_draft_expr)
                                .hint_text("e.g. freight * 1.15")
                                .desired_width(140.0),
                        );
                    });
                    if ui.button("+ Add Formula").clicked() {
                        let alias = self.formula_draft_alias.clone();
                        let expr = self.formula_draft_expr.clone();
                        self.add_canvas_formula(alias, expr);
                        self.formula_draft_expr.clear();
                    }

                    ui.add_space(8.0);
                    if ui.button("Close Palette").clicked() {
                        self.canvas_field_selector_open = false;
                    }
                });
            if !is_open {
                self.canvas_field_selector_open = false;
            }
        }
    }
}
