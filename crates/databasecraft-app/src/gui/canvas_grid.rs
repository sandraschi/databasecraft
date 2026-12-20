//! Relational Canvas: the spanned record grid (headers, cells, edits, drag and resize).

use super::canvas_band::grid_band;
use super::canvas_headers::grid_headers;
use super::canvas_row::grid_row;
use super::*;

/// Read-only inputs shared by the band, header and row painters.
pub(super) struct GridCtx<'a> {
    pub(super) sky_blue: Color32,
    pub(super) amber: Color32,
    pub(super) palette: CanvasPalette,
    pub(super) current_table: String,
    pub(super) font_size: f32,
    pub(super) pad: (i8, i8),
    pub(super) min_row_h: f32,
    pub(super) density: CanvasDensity,
    pub(super) root_cols: Vec<String>,
    pub(super) inlined_lookups: Vec<CanvasInlinedLookup>,
    pub(super) nested_rels: Vec<CanvasNestedRelation>,
    pub(super) rollups: Vec<CanvasAggregation>,
    pub(super) formulas: Vec<CanvasFormula>,
    pub(super) pk_col: String,
    pub(super) col_widths_map: std::collections::HashMap<String, f32>,
    pub(super) sort_map: std::collections::HashMap<String, &'static str>,
    pub(super) active_dragged_col: Option<String>,
    pub(super) active_drop_target: Option<(String, bool)>,
    pub(super) header_h: f32,
    pub(super) current_pointer_pos: Option<egui::Pos2>,
    pub(super) relations: Option<&'a TableRelations>,
    pub(super) selected_cell: &'a Option<(String, usize, String)>,
}

/// Mutations the painters ask for; applied after the grid is drawn.
#[derive(Default)]
pub(super) struct GridActions {
    pub(super) commit_cell: bool,
    pub(super) cancel_cell: bool,
    pub(super) start_cell_edit: Option<(String, String, Value, String, String)>,
    pub(super) toggle_sort_col: Option<String>,
    pub(super) reorder_action: Option<(String, String, bool)>,
    pub(super) resize_action: Option<(String, f32)>,
    pub(super) reset_action: Option<String>,
    pub(super) start_drag_col: Option<String>,
    pub(super) update_drop_target: Option<Option<(String, bool)>>,
    pub(super) clear_drag: bool,
    pub(super) hide_col_action: Option<String>,
    pub(super) cell_filter_action: Option<(String, FilterOp, Value)>,
    pub(super) header_sprout_action: Option<(String, bool)>,
    pub(super) header_inline_action: Option<String>,
    pub(super) new_selected_cell: Option<(String, usize, String)>,
}

impl DatabaseCraftGui {
    pub(crate) fn canvas_grid(&mut self, ui: &mut egui::Ui) {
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
                            tln!(
                                "Perspective: {n} record",
                                "Perspective: {n} records",
                                filtered_records.len()
                            ),
                        );
                        ui.colored_label(
                            sky_blue,
                            tln!(
                                "• {n} sprouted subquery",
                                "• {n} sprouted subqueries",
                                sprouted_count
                            ),
                        );
                        ui.colored_label(
                            amber,
                            tln!("• {n} rollup", "• {n} rollups", rollup_count),
                        );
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
                                    egui::Button::new(tl!("Next ›")).small(),
                                )
                                .clicked()
                            {
                                page_action = Some(1);
                            }
                            ui.colored_label(muted_gray, tlf!("Page {page}", "page" => cur_page));
                            if ui
                                .add_enabled(
                                    cur_offset > 0,
                                    egui::Button::new(tl!("‹ Prev")).small(),
                                )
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
                            ui.colored_label(muted_gray, tl!("Rows:"));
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

                    let mut a = GridActions::default();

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
                    let g = GridCtx {
                        sky_blue,
                        amber,
                        palette,
                        current_table: current_table.clone(),
                        font_size,
                        pad,
                        min_row_h,
                        density,
                        root_cols,
                        inlined_lookups,
                        nested_rels,
                        rollups,
                        formulas,
                        pk_col,
                        col_widths_map,
                        sort_map,
                        active_dragged_col,
                        active_drop_target,
                        header_h: min_row_h + 4.0,
                        current_pointer_pos: ui.input(|i| i.pointer.hover_pos()),
                        relations: self.canvas_relations.as_ref(),
                        selected_cell: &self.selected_cell,
                    };
                    egui::ScrollArea::both().show(ui, |ui| {
                        // Outer container with hairline borders
                        egui::Frame::group(ui.style())
                            .fill(g.palette.bg_canvas)
                            .stroke(egui::Stroke::new(1.0, g.palette.border_hairline))
                            .inner_margin(0.0)
                            .show(ui, |ui| {
                                // 1. TIER 1: Table Ownership Header Band
                                grid_band(ui, &g, &mut a);

                                let pointer_released = ui.input(|i| i.pointer.any_released());

                                // 2. TIER 2: Column Headers
                                grid_headers(ui, &g, &mut a);

                                // Drag-and-drop finalizing
                                if pointer_released {
                                    if let (Some(ref dragged), Some((ref target, is_after))) =
                                        (&g.active_dragged_col, &g.active_drop_target)
                                    {
                                        if dragged != target {
                                            a.reorder_action =
                                                Some((dragged.clone(), target.clone(), *is_after));
                                        }
                                    }
                                    a.clear_drag = true;
                                }

                                if let Some(ref dragged) = g.active_dragged_col {
                                    let tooltip_pos =
                                        g.current_pointer_pos.unwrap_or(egui::pos2(120.0, 120.0))
                                            + Vec2::new(14.0, 14.0);
                                    egui::Area::new(ui.make_persistent_id("col_drag_tooltip"))
                                        .order(egui::Order::Tooltip)
                                        .fixed_pos(tooltip_pos)
                                        .show(ui.ctx(), |ui| {
                                            egui::Frame::popup(ui.style()).show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    ui.colored_label(
                                                        Color32::from_rgb(148, 163, 184),
                                                        tl!("⇄ Reordering Column:"),
                                                    );
                                                    ui.colored_label(
                                                        g.sky_blue,
                                                        egui::RichText::new(dragged).strong(),
                                                    );
                                                });
                                            });
                                        });
                                }

                                // 3. CONTINUOUS ROW BLOCKS
                                for (row_idx, record) in filtered_records.iter().enumerate() {
                                    grid_row(
                                        ui,
                                        &g,
                                        &mut a,
                                        &mut self.active_cell_edit,
                                        row_idx,
                                        record,
                                    );
                                }
                            });
                    });

                    if let Some(cell) = a.new_selected_cell {
                        self.selected_cell = Some(cell);
                    }
                    if a.commit_cell {
                        self.commit_cell_edit();
                    }
                    if a.cancel_cell {
                        self.cancel_cell_edit();
                    }
                    if let Some((table, pk_col, pk_val, col, val_str)) = a.start_cell_edit {
                        self.active_cell_edit = Some(ActiveCellEdit {
                            table,
                            pk_col,
                            pk_val,
                            col,
                            initial_str: val_str.clone(),
                            edit_str: val_str,
                        });
                    }
                    if let Some(col) = a.toggle_sort_col {
                        self.toggle_canvas_sort(&col);
                    }
                    if let Some((from, to, drop_after)) = a.reorder_action {
                        self.reorder_canvas_column(&from, &to, drop_after);
                    }
                    if let Some((col, new_w)) = a.resize_action {
                        self.set_column_width(&col, new_w);
                    }
                    if let Some(col) = a.reset_action {
                        self.canvas_column_widths.remove(&col);
                        if let Some(ref mut spec) = self.canvas_spec {
                            spec.set_column_width(&col, 135);
                        }
                    }
                    if let Some(col) = a.start_drag_col {
                        self.canvas_dragged_col = Some(col);
                    }
                    if let Some(target) = a.update_drop_target {
                        self.canvas_drop_target = target;
                    }
                    if a.clear_drag {
                        self.canvas_dragged_col = None;
                        self.canvas_drop_target = None;
                    }
                    if let Some(col) = a.hide_col_action {
                        self.set_column_visibility(&col, false);
                    }
                    if let Some((col, op, val)) = a.cell_filter_action {
                        self.add_canvas_filter(col, op, val);
                    }
                    if let Some((rel, is_rev)) = a.header_sprout_action {
                        self.sprout_relation(&rel, is_rev);
                    }
                    if let Some(rel) = a.header_inline_action {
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
                    tlf!(
                        "Canvas Error: {error}",
                        "error" => res["error"].as_str().unwrap_or(&tl!("Unknown"))
                    ),
                );
            }
        } else {
            ui.label(tl!(
                "Select a table from the left navigation rail to initialize the Relational Canvas."
            ));
        }
    }
}
