//! Relational Canvas grid, tier 2: column headers (sort, resize, drag, menus).

use super::canvas_grid::{GridActions, GridCtx};
use super::*;

pub(super) fn grid_headers(ui: &mut egui::Ui, g: &GridCtx, a: &mut GridActions) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;

        let header_bg = g.palette.bg_header;
        let border_stroke = egui::Stroke::new(1.0, g.palette.border_hairline);

        // Row index column header
        let idx_w = 38.0;
        egui::Frame::new()
            .fill(header_bg)
            .stroke(border_stroke)
            .inner_margin(egui::Margin::symmetric(6, 4))
            .show(ui, |ui| {
                ui.set_width(idx_w);
                ui.set_height(g.header_h);
                ui.colored_label(g.palette.text_muted, "#");
            });

        // Root table column headers with interactive sorting, resizing, and drag-and-drop reordering
        for col in &g.root_cols {
            let col_width = g.col_widths_map.get(col).copied().unwrap_or(135.0);
            let is_dragged = g.active_dragged_col.as_deref() == Some(col.as_str());
            let sort_icon = g.sort_map.get(&col.to_lowercase()).copied().unwrap_or("");

            let bg_col = if is_dragged {
                g.palette.bg_header_drag
            } else {
                header_bg
            };

            // Column Header Box
            let (header_rect, header_resp) = ui.allocate_exact_size(
                Vec2::new(col_width, g.header_h),
                egui::Sense::click_and_drag(),
            );

            if let Some(ref dragged) = g.active_dragged_col {
                if dragged != col && header_resp.hovered() {
                    let is_after = g
                        .current_pointer_pos
                        .map(|p| p.x > header_rect.center().x)
                        .unwrap_or(false);
                    a.update_drop_target = Some(Some((col.clone(), is_after)));
                }
            }

            if header_resp.drag_started() {
                a.start_drag_col = Some(col.clone());
            }

            if header_resp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            }

            if header_resp.clicked() && !header_resp.dragged() {
                a.toggle_sort_col = Some(col.clone());
            }
            header_resp.context_menu(|ui| {
                if ui.button(tl!("Toggle Sort")).clicked() {
                    a.toggle_sort_col = Some(col.clone());
                    ui.close();
                }
                if ui.button(tl!("Hide Column")).clicked() {
                    a.hide_col_action = Some(col.clone());
                    ui.close();
                }
                if ui.button(tl!("Reset Width")).clicked() {
                    a.reset_action = Some(col.clone());
                    ui.close();
                }
            });

            ui.painter().rect_filled(header_rect, 0.0, bg_col);
            ui.painter()
                .rect_stroke(header_rect, 0.0, border_stroke, egui::StrokeKind::Inside);

            let label_color = if is_dragged {
                g.palette.accent_selection
            } else {
                g.palette.text_header
            };
            let header_label = format!("{}{sort_icon}", col.to_uppercase());
            ui.painter().text(
                header_rect.center(),
                egui::Align2::CENTER_CENTER,
                header_label,
                egui::FontId::proportional(g.font_size),
                label_color,
            );

            // Drop target indicator line
            if let Some((ref target, is_after)) = g.active_drop_target {
                if target == col {
                    let drop_x = if is_after {
                        header_rect.right()
                    } else {
                        header_rect.left()
                    };
                    ui.painter().vline(
                        drop_x,
                        header_rect.y_range(),
                        egui::Stroke::new(3.0, g.palette.accent_selection),
                    );
                }
            }

            // Column Resize Handle
            let (resize_rect, resize_resp) =
                ui.allocate_exact_size(Vec2::new(6.0, g.header_h), egui::Sense::click_and_drag());
            if resize_resp.hovered() || resize_resp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeColumn);
            }
            if resize_resp.dragged() {
                let delta = resize_resp.drag_delta().x;
                a.resize_action = Some((col.clone(), col_width + delta));
            }
            if resize_resp.double_clicked() {
                a.reset_action = Some(col.clone());
            }
            let divider_col = if resize_resp.dragged() {
                g.palette.accent_selection
            } else if resize_resp.hovered() {
                g.palette.accent_primary
            } else {
                g.palette.border_hairline
            };
            ui.painter().vline(
                resize_rect.center().x,
                resize_rect.y_range(),
                egui::Stroke::new(
                    if resize_resp.hovered() || resize_resp.dragged() {
                        2.0
                    } else {
                        1.0
                    },
                    divider_col,
                ),
            );
        }

        // Inlined lookups column headers
        for lookup in &g.inlined_lookups {
            let col_width = g
                .col_widths_map
                .get(&lookup.alias)
                .copied()
                .unwrap_or(135.0);
            let (header_rect, _) =
                ui.allocate_exact_size(Vec2::new(col_width, g.header_h), egui::Sense::hover());
            ui.painter()
                .rect_filled(header_rect, 0.0, g.palette.tier2_lookup_bg);
            ui.painter()
                .rect_stroke(header_rect, 0.0, border_stroke, egui::StrokeKind::Inside);
            ui.painter().text(
                header_rect.center(),
                egui::Align2::CENTER_CENTER,
                lookup.alias.to_uppercase(),
                egui::FontId::proportional(g.font_size),
                g.palette.tier1_lookup_text,
            );

            // Resize handle for inlined lookup
            let (resize_rect, resize_resp) =
                ui.allocate_exact_size(Vec2::new(6.0, g.header_h), egui::Sense::click_and_drag());
            if resize_resp.hovered() || resize_resp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeColumn);
            }
            if resize_resp.dragged() {
                let delta = resize_resp.drag_delta().x;
                a.resize_action = Some((lookup.alias.clone(), col_width + delta));
            }
            if resize_resp.double_clicked() {
                a.reset_action = Some(lookup.alias.clone());
            }
            let div_col = if resize_resp.dragged() {
                g.palette.accent_selection
            } else if resize_resp.hovered() {
                g.palette.tier1_lookup_text
            } else {
                g.palette.border_hairline
            };
            ui.painter().vline(
                resize_rect.center().x,
                resize_rect.y_range(),
                egui::Stroke::new(
                    if resize_resp.hovered() || resize_resp.dragged() {
                        2.0
                    } else {
                        1.0
                    },
                    div_col,
                ),
            );
        }

        // Subquery column headers
        for rel in &g.nested_rels {
            let (sub_idx_rect, _) =
                ui.allocate_exact_size(Vec2::new(38.0, g.header_h), egui::Sense::hover());
            ui.painter()
                .rect_filled(sub_idx_rect, 0.0, g.palette.tier2_sub_bg);
            ui.painter()
                .rect_stroke(sub_idx_rect, 0.0, border_stroke, egui::StrokeKind::Inside);
            ui.painter().text(
                sub_idx_rect.center(),
                egui::Align2::CENTER_CENTER,
                "#",
                egui::FontId::proportional(g.font_size),
                g.palette.text_muted,
            );

            for c in &rel.columns {
                if !c.visible {
                    continue;
                }
                let col_name = c.alias.as_deref().unwrap_or(&c.name);
                let sub_key = format!("{}.{}", rel.relation_name, col_name);
                let col_width = g.col_widths_map.get(&sub_key).copied().unwrap_or(135.0);

                let (header_rect, _) =
                    ui.allocate_exact_size(Vec2::new(col_width, g.header_h), egui::Sense::hover());
                ui.painter()
                    .rect_filled(header_rect, 0.0, g.palette.tier2_sub_bg);
                ui.painter()
                    .rect_stroke(header_rect, 0.0, border_stroke, egui::StrokeKind::Inside);
                ui.painter().text(
                    header_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    col_name.to_uppercase(),
                    egui::FontId::proportional(g.font_size),
                    g.palette.tier1_sub_text,
                );

                // Resize handle
                let (resize_rect, resize_resp) = ui
                    .allocate_exact_size(Vec2::new(6.0, g.header_h), egui::Sense::click_and_drag());
                if resize_resp.hovered() || resize_resp.dragged() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeColumn);
                }
                if resize_resp.dragged() {
                    let delta = resize_resp.drag_delta().x;
                    a.resize_action = Some((sub_key.clone(), col_width + delta));
                }
                if resize_resp.double_clicked() {
                    a.reset_action = Some(sub_key.clone());
                }
                let div_col = if resize_resp.dragged() {
                    g.palette.accent_selection
                } else if resize_resp.hovered() {
                    g.palette.tier1_sub_text
                } else {
                    g.palette.border_hairline
                };
                ui.painter().vline(
                    resize_rect.center().x,
                    resize_rect.y_range(),
                    egui::Stroke::new(
                        if resize_resp.hovered() || resize_resp.dragged() {
                            2.0
                        } else {
                            1.0
                        },
                        div_col,
                    ),
                );
            }
        }

        // Rollup column headers
        for agg in &g.rollups {
            let col_width = g.col_widths_map.get(&agg.alias).copied().unwrap_or(135.0);
            let (header_rect, _) =
                ui.allocate_exact_size(Vec2::new(col_width, g.header_h), egui::Sense::hover());
            ui.painter()
                .rect_filled(header_rect, 0.0, g.palette.tier2_rollup_bg);
            ui.painter()
                .rect_stroke(header_rect, 0.0, border_stroke, egui::StrokeKind::Inside);
            ui.painter().text(
                header_rect.center(),
                egui::Align2::CENTER_CENTER,
                format!("∑ {}", agg.alias.to_uppercase()),
                egui::FontId::proportional(g.font_size),
                g.palette.tier1_rollup_text,
            );

            // Resize handle
            let (resize_rect, resize_resp) =
                ui.allocate_exact_size(Vec2::new(6.0, g.header_h), egui::Sense::click_and_drag());
            if resize_resp.hovered() || resize_resp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeColumn);
            }
            if resize_resp.dragged() {
                let delta = resize_resp.drag_delta().x;
                a.resize_action = Some((agg.alias.clone(), col_width + delta));
            }
            if resize_resp.double_clicked() {
                a.reset_action = Some(agg.alias.clone());
            }
            let div_col = if resize_resp.dragged() {
                g.palette.accent_selection
            } else if resize_resp.hovered() {
                g.palette.tier1_rollup_text
            } else {
                g.palette.border_hairline
            };
            ui.painter().vline(
                resize_rect.center().x,
                resize_rect.y_range(),
                egui::Stroke::new(
                    if resize_resp.hovered() || resize_resp.dragged() {
                        2.0
                    } else {
                        1.0
                    },
                    div_col,
                ),
            );
        }

        // Formula column headers
        for formula in &g.formulas {
            let col_width = g
                .col_widths_map
                .get(&formula.alias)
                .copied()
                .unwrap_or(135.0);
            let (header_rect, _) = ui
                .allocate_exact_size(Vec2::new(col_width + 6.0, g.header_h), egui::Sense::hover());
            ui.painter()
                .rect_filled(header_rect, 0.0, g.palette.tier2_lookup_bg);
            ui.painter()
                .rect_stroke(header_rect, 0.0, border_stroke, egui::StrokeKind::Inside);
            ui.painter().text(
                header_rect.center(),
                egui::Align2::CENTER_CENTER,
                format!("fx {}", formula.alias.to_uppercase()),
                egui::FontId::proportional(g.font_size),
                g.palette.tier1_lookup_text,
            );
        }
    });
}
