//! Relational Canvas grid, tier 3: one record row (cells, edits, nested blocks).

use super::canvas_grid::{GridActions, GridCtx};
use super::*;

pub(super) fn grid_row(
    ui: &mut egui::Ui,
    g: &GridCtx,
    a: &mut GridActions,
    cell_edit: &mut Option<ActiveCellEdit>,
    row_idx: usize,
    record: &Value,
) {
    if let Some(obj) = record.as_object() {
        let row_bg = if row_idx.is_multiple_of(2) {
            g.palette.bg_canvas
        } else {
            g.palette.bg_zebra
        };
        let border_stroke = egui::Stroke::new(1.0, g.palette.border_hairline);
        let parent_sep_stroke = egui::Stroke::new(1.0, g.palette.border_parent_sep);

        egui::Frame::new()
                                                    .fill(row_bg)
                                                    .stroke(parent_sep_stroke)
                                                    .show(ui, |ui| {
                                                        ui.horizontal(|ui| {
                                                            ui.spacing_mut().item_spacing =
                                                                Vec2::ZERO;
                                                            ui.spacing_mut().interact_size.y =
                                                                g.min_row_h;

                                                            // Row number gutter
                                                            egui::Frame::new()
                                                                .fill(g.palette.bg_header)
                                                                .stroke(border_stroke)
                                                                .inner_margin(
                                                                    egui::Margin::symmetric(
                                                                        6, g.pad.1,
                                                                    ),
                                                                )
                                                                .show(ui, |ui| {
                                                                    ui.set_width(38.0);
                                                                    ui.colored_label(
                                                                        g.palette.text_muted,
                                                                        format!("{}", row_idx + 1),
                                                                    );
                                                                });

                                                            // Root columns with interactive cell editing & selection ring
                                                            let row_pk_val = obj
                                                                .get(&g.pk_col)
                                                                .cloned()
                                                                .unwrap_or(Value::Number(
                                                                    (row_idx as i64).into(),
                                                                ));

                                                            for col in &g.root_cols {
                                                                let col_width = g.col_widths_map.get(col).copied().unwrap_or(135.0);
                                                                let cell_total_w = col_width + 6.0;
                                                                let val = obj
                                                                    .get(col)
                                                                    .unwrap_or(&Value::Null);

                                                                let is_selected_cell = g.selected_cell
                                                                    .as_ref()
                                                                    .is_some_and(|(t, r, c)| {
                                                                        t == &g.current_table
                                                                            && *r == row_idx
                                                                            && c == col
                                                                    });

                                                                let is_editing = (*cell_edit)
                                                                    .as_ref()
                                                                    .is_some_and(|e| {
                                                                        e.table == g.current_table
                                                                            && e.pk_val
                                                                                == row_pk_val
                                                                            && e.col == *col
                                                                    });

                                                                let cell_stroke = if is_selected_cell || is_editing {
                                                                    egui::Stroke::new(2.0, g.palette.accent_selection)
                                                                } else {
                                                                    border_stroke
                                                                };

                                                                egui::Frame::new()
                                                                    .stroke(cell_stroke)
                                                                    .inner_margin(
                                                                        egui::Margin::symmetric(
                                                                            g.pad.0, g.pad.1,
                                                                        ),
                                                                    )
                                                                    .show(ui, |ui| {
                                                                        ui.set_width(cell_total_w - (g.pad.0 as f32 * 2.0));
                                                                        if is_editing {
                                                                            ui.horizontal(|ui| {
                                                                                if let Some(
                                                                                    ref mut edit,
                                                                                ) = *cell_edit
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
                                                                                        a.commit_cell = true;
                                                                                    }
                                                                                }
                                                                                if ui.button("✓").clicked() {
                                                                                    a.commit_cell = true;
                                                                                }
                                                                                if ui.button("×").clicked() {
                                                                                    a.cancel_cell = true;
                                                                                }
                                                                            });
                                                                        } else {
                                                                            let cell_resp = ui.scope(|ui| {
                                                                                render_formatted_cell(
                                                                                    ui, col, val, g.density, &g.palette,
                                                                                );
                                                                            }).response;

                                                                            if cell_resp.clicked() {
                                                                                a.new_selected_cell = Some((
                                                                                    g.current_table.clone(),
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
                                                                                a.start_cell_edit = Some((
                                                                                    g.current_table.clone(),
                                                                                    g.pk_col.clone(),
                                                                                    row_pk_val.clone(),
                                                                                    col.clone(),
                                                                                    val_str,
                                                                                ));
                                                                            }

                                                                            cell_resp.context_menu(|ui| {
                                                                                if val.is_null() {
                                                                                    if ui.button(tlf!("Filter: {col} IS NULL", "col" => col)).clicked() {
                                                                                        a.cell_filter_action = Some((col.clone(), FilterOp::IsNull, Value::Null));
                                                                                        ui.close();
                                                                                    }
                                                                                    if ui.button(tlf!("Filter: {col} IS NOT NULL", "col" => col)).clicked() {
                                                                                        a.cell_filter_action = Some((col.clone(), FilterOp::IsNotNull, Value::Null));
                                                                                        ui.close();
                                                                                    }
                                                                                } else {
                                                                                    let preview = match val {
                                                                                        Value::String(s) => s.clone(),
                                                                                        _ => val.to_string(),
                                                                                    };
                                                                                    if ui.button(tlf!("Filter: {col} = {value}", "col" => col, "value" => preview)).clicked() {
                                                                                        a.cell_filter_action = Some((col.clone(), FilterOp::Eq, val.clone()));
                                                                                        ui.close();
                                                                                    }
                                                                                    if ui.button(tlf!("Filter: {col} != {value}", "col" => col, "value" => preview)).clicked() {
                                                                                        a.cell_filter_action = Some((col.clone(), FilterOp::Neq, val.clone()));
                                                                                        ui.close();
                                                                                    }
                                                                                    if ui.button(tl!("Copy Value")).clicked() {
                                                                                        ui.ctx().copy_text(preview);
                                                                                        ui.close();
                                                                                    }
                                                                                }
                                                                                ui.separator();
                                                                                if ui.button(tl!("Edit Cell")).clicked() {
                                                                                    let val_str = match val {
                                                                                        Value::String(s) => s.clone(),
                                                                                        Value::Null => "".to_string(),
                                                                                        _ => val.to_string(),
                                                                                    };
                                                                                    a.start_cell_edit = Some((
                                                                                        g.current_table.clone(),
                                                                                        g.pk_col.clone(),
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
                                                            for lookup in &g.inlined_lookups {
                                                                let col_width = g.col_widths_map.get(&lookup.alias).copied().unwrap_or(135.0);
                                                                let cell_total_w = col_width + 6.0;
                                                                let val = obj
                                                                    .get(&lookup.alias)
                                                                    .unwrap_or(&Value::Null);
                                                                egui::Frame::new()
                                                                    .stroke(border_stroke)
                                                                    .inner_margin(
                                                                        egui::Margin::symmetric(
                                                                            g.pad.0, g.pad.1,
                                                                        ),
                                                                    )
                                                                    .show(ui, |ui| {
                                                                        ui.set_width(cell_total_w - (g.pad.0 as f32 * 2.0));
                                                                        render_formatted_cell(
                                                                            ui,
                                                                            &lookup.alias,
                                                                            val,
                                                                            g.density,
                                                                            &g.palette,
                                                                        );
                                                                    });
                                                            }

                                                            // Sprouted subquery tables
                                                            for rel in &g.nested_rels {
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
                                                                                    g.pad.0, g.pad.1,
                                                                                ),
                                                                            )
                                                                            .show(ui, |ui| {
                                                                                ui.colored_label(
                                                                                    g.palette.text_muted,
                                                                                    tl!("(empty)"),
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
                                                                                    g.palette.bg_sub_even
                                                                                } else {
                                                                                    g.palette.bg_sub_odd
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
                                                                                        .inner_margin(egui::Margin::symmetric(6, g.pad.1))
                                                                                        .show(ui, |ui| {
                                                                                            ui.set_width(38.0);
                                                                                            ui.colored_label(g.palette.text_muted, format!("{}.", c_idx + 1));
                                                                                        });

                                                                                    if let Some(c_obj) = c_row.as_object() {
                                                                                        for c in &rel.columns {
                                                                                            if !c.visible {
                                                                                                continue;
                                                                                            }
                                                                                            let key = c.alias.as_deref().unwrap_or(&c.name);
                                                                                            let sub_key = format!("{}.{}", rel.relation_name, key);
                                                                                            let col_width = g.col_widths_map.get(&sub_key).copied().unwrap_or(135.0);
                                                                                            let cell_total_w = col_width + 6.0;
                                                                                            let val = c_obj.get(key).unwrap_or(&Value::Null);
                                                                                            egui::Frame::new()
                                                                                                .stroke(border_stroke)
                                                                                                .inner_margin(egui::Margin::symmetric(g.pad.0, g.pad.1))
                                                                                                .show(ui, |ui| {
                                                                                                    ui.set_width(cell_total_w - (g.pad.0 as f32 * 2.0));
                                                                                                    render_formatted_cell(ui, &c.name, val, g.density, &g.palette);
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
                                                                                g.pad.0, g.pad.1,
                                                                            ),
                                                                        )
                                                                        .show(ui, |ui| {
                                                                            ui.colored_label(
                                                                                g.palette.text_muted, "null",
                                                                            );
                                                                        });
                                                                }
                                                            }

                                                            // Inline Rollups
                                                            for agg in &g.rollups {
                                                                let col_width = g.col_widths_map.get(&agg.alias).copied().unwrap_or(135.0);
                                                                let cell_total_w = col_width + 6.0;
                                                                let val = obj
                                                                    .get(&agg.alias)
                                                                    .unwrap_or(&Value::Null);
                                                                egui::Frame::new()
                                                                    .stroke(border_stroke)
                                                                    .inner_margin(
                                                                        egui::Margin::symmetric(
                                                                            g.pad.0, g.pad.1,
                                                                        ),
                                                                    )
                                                                    .show(ui, |ui| {
                                                                        ui.set_width(cell_total_w - (g.pad.0 as f32 * 2.0));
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
                                                                                    g.font_size,
                                                                                    egui::FontFamily::Monospace,
                                                                                );
                                                                            ui.label(
                                                                                egui::RichText::new(
                                                                                    formatted,
                                                                                )
                                                                                .font(font_id)
                                                                                .color(g.amber)
                                                                                .strong(),
                                                                            );
                                                                        } else {
                                                                            ui.label(
                                                                                egui::RichText::new(
                                                                                    val.to_string(),
                                                                                )
                                                                                .size(g.font_size)
                                                                                .color(g.amber),
                                                                            );
                                                                        }
                                                                    });
                                                            }

                                                            // Calculated Formula Columns
                                                            for formula in &g.formulas {
                                                                let col_width = g.col_widths_map.get(&formula.alias).copied().unwrap_or(135.0);
                                                                let cell_total_w = col_width + 6.0;
                                                                let val = obj
                                                                    .get(&formula.alias)
                                                                    .unwrap_or(&Value::Null);
                                                                egui::Frame::new()
                                                                    .stroke(border_stroke)
                                                                    .inner_margin(
                                                                        egui::Margin::symmetric(
                                                                            g.pad.0, g.pad.1,
                                                                        ),
                                                                    )
                                                                    .show(ui, |ui| {
                                                                        ui.set_width(cell_total_w - (g.pad.0 as f32 * 2.0));
                                                                        render_formatted_cell(
                                                                            ui,
                                                                            &formula.alias,
                                                                            val,
                                                                            g.density,
                                                                            &g.palette,
                                                                        );
                                                                    });
                                                            }
                                                        });
                                                    });
    }
}
