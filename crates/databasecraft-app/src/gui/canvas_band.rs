//! Relational Canvas grid, tier 1: the table ownership band.

use super::canvas_grid::{GridActions, GridCtx};
use super::*;

pub(super) fn grid_band(ui: &mut egui::Ui, g: &GridCtx, a: &mut GridActions) {
    ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing = Vec2::ZERO;

                                            // Root Table Header Box with 1-click + Rel menu
                                            let root_title = g.current_table.to_uppercase();
                                            egui::Frame::new()
                                                .fill(g.palette.tier1_root_bg)
                                                .stroke(egui::Stroke::new(
                                                    1.0,
                                                    g.palette.tier1_root_border,
                                                ))
                                                .inner_margin(egui::Margin::symmetric(10, 3))
                                                .show(ui, |ui| {
                                                    ui.horizontal(|ui| {
                                                        ui.strong(
                                                            egui::RichText::new(root_title)
                                                                .size(g.font_size + 1.0)
                                                                .color(g.palette.tier1_root_text),
                                                        );
                                                        if let Some(rels) = g.relations {
                                                            if !rels.reverse_relations.is_empty()
                                                                || !rels.forward_relations.is_empty()
                                                            {
                                                                ui.menu_button(
                                                                    egui::RichText::new("+")
                                                                        .color(g.palette.tier1_root_text)
                                                                        .strong(),
                                                                    |ui| {
                                                                        for r in &rels.reverse_relations {
                                                                            if ui.button(tlf!("Sprout {name} (1:N)", "name" => r.relation_name)).clicked() {
                                                                                a.header_sprout_action = Some((r.relation_name.clone(), true));
                                                                                ui.close();
                                                                            }
                                                                        }
                                                                        for r in &rels.forward_relations {
                                                                            if ui.button(tlf!("Sprout {name} (N:1)", "name" => r.relation_name)).clicked() {
                                                                                a.header_sprout_action = Some((r.relation_name.clone(), false));
                                                                                ui.close();
                                                                            }
                                                                            if ui.button(tlf!("Inline {name} (N:1)", "name" => r.relation_name)).clicked() {
                                                                                a.header_inline_action = Some(r.relation_name.clone());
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
                                            if !g.inlined_lookups.is_empty() {
                                                egui::Frame::new()
                                                    .fill(g.palette.tier1_lookup_bg)
                                                    .stroke(egui::Stroke::new(
                                                        1.0,
                                                        g.palette.tier1_lookup_border,
                                                    ))
                                                    .inner_margin(egui::Margin::symmetric(12, 4))
                                                    .show(ui, |ui| {
                                                        ui.strong(
                                                            egui::RichText::new(tlf!(
                                                                "{n} INLINED",
                                                                "n" => g.inlined_lookups.len()
                                                            ))
                                                            .size(g.font_size + 1.0)
                                                            .color(g.palette.tier1_lookup_text),
                                                        );
                                                    });
                                            }

                                            // Nested Subquery Bands
                                            for rel in &g.nested_rels {
                                                let sub_title = format!(
                                                    "▸ {}",
                                                    rel.relation_name.to_uppercase()
                                                );
                                                egui::Frame::new()
                                                    .fill(g.palette.tier1_sub_bg)
                                                    .stroke(egui::Stroke::new(
                                                        1.0,
                                                        g.palette.tier1_sub_border,
                                                    ))
                                                    .inner_margin(egui::Margin::symmetric(12, 4))
                                                    .show(ui, |ui| {
                                                        ui.strong(
                                                            egui::RichText::new(sub_title)
                                                                .size(g.font_size + 1.0)
                                                                .color(g.palette.tier1_sub_text),
                                                        );
                                                    });
                                            }

                                            // Rollups Band
                                            if !g.rollups.is_empty() {
                                                egui::Frame::new()
                                                    .fill(g.palette.tier1_rollup_bg)
                                                    .stroke(egui::Stroke::new(
                                                        1.0,
                                                        g.palette.tier1_rollup_border,
                                                    ))
                                                    .inner_margin(egui::Margin::symmetric(12, 4))
                                                    .show(ui, |ui| {
                                                        ui.strong(
                                                            egui::RichText::new(tl!("∑ ROLLUPS"))
                                                                .size(g.font_size + 1.0)
                                                                .color(g.palette.tier1_rollup_text),
                                                        );
                                                    });
                                            }

                                            // Formulas Band
                                            if !g.formulas.is_empty() {
                                                egui::Frame::new()
                                                    .fill(g.palette.tier1_lookup_bg)
                                                    .stroke(egui::Stroke::new(
                                                        1.0,
                                                        g.palette.tier1_lookup_border,
                                                    ))
                                                    .inner_margin(egui::Margin::symmetric(12, 4))
                                                    .show(ui, |ui| {
                                                        ui.strong(
                                                            egui::RichText::new(tl!("fx FORMULAS"))
                                                                .size(g.font_size + 1.0)
                                                                .color(g.palette.tier1_lookup_text),
                                                        );
                                                    });
                                            }
                                        });
}
