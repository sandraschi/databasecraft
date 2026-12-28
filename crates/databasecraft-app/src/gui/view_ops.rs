//! Profiler view.

use super::*;

impl DatabaseCraftGui {
    pub(crate) fn view_profiler(&mut self, ui: &mut egui::Ui) {
        let palette = self.skin.palette();
        let emerald_bright = palette.accent_ok;
        let sky_blue = palette.accent_a;
        let amber = palette.accent_warn;
        let muted_gray = palette.text_secondary;
        ui.horizontal(|ui| {
            ui.heading(tlf!(
                "Data Profiler & Quality Metrics: {table}",
                "table" => self.selected_table.clone().unwrap_or_else(|| tl!("None"))
            ));
            ui.separator();
            if ui.button(tl!("⟳ Re-profile")).clicked() {
                self.run_profiler();
            }
        });
        ui.separator();

        if let Some(ref res) = self.profiler_result {
            if res["success"] == true {
                let prof = &res["profile"];
                ui.colored_label(
                    emerald_bright,
                    tlf!(
                        "Total Records: {rows} • Table: {table}",
                        "rows" => &prof["total_rows"],
                        "table" => &prof["table"]
                    ),
                );

                egui::ScrollArea::both().show(ui, |ui| {
                    egui::Grid::new("profiler_grid")
                        .striped(true)
                        .spacing(Vec2::new(16.0, 6.0))
                        .show(ui, |ui| {
                            ui.strong(tl!("Column"));
                            ui.strong(tl!("Type"));
                            ui.strong(tl!("Nulls"));
                            ui.strong(tl!("Distinct Values"));
                            ui.strong(tl!("Min Bound"));
                            ui.strong(tl!("Max Bound"));
                            ui.end_row();

                            if let Some(cols) = prof["columns"].as_array() {
                                for col in cols {
                                    ui.colored_label(
                                        emerald_bright,
                                        col["name"].as_str().unwrap_or(""),
                                    );
                                    ui.colored_label(
                                        muted_gray,
                                        col["data_type"].as_str().unwrap_or(""),
                                    );
                                    let nulls = col["null_count"].as_u64().unwrap_or(0);
                                    if nulls > 0 {
                                        ui.colored_label(amber, format!("{nulls}"));
                                    } else {
                                        ui.label("0");
                                    }
                                    ui.colored_label(
                                        sky_blue,
                                        format!("{}", col["distinct_count"]),
                                    );
                                    ui.label(col["min_value"].as_str().unwrap_or("-"));
                                    ui.label(col["max_value"].as_str().unwrap_or("-"));
                                    ui.end_row();
                                }
                            }
                        });
                });
            }
        }
    }
}
