//! Cell rendering for the canvas and table grids: currency, status pills, palette.

use super::*;

pub(super) fn format_currency(val: f64) -> String {
    let sign = if val < 0.0 { "-" } else { "" };
    let abs = val.abs();
    let int_part = abs.trunc() as u64;
    let frac_part = (abs.fract() * 100.0).round() as u64;

    // Add thousands commas
    let s = int_part.to_string();
    let mut formatted_int = String::new();
    let len = s.len();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (len - i).is_multiple_of(3) {
            formatted_int.push(',');
        }
        formatted_int.push(ch);
    }
    format!("{sign}${formatted_int}.{frac_part:02}")
}

pub(super) fn render_status_pill(
    ui: &mut egui::Ui,
    text: &str,
    bg: Color32,
    border: Color32,
    text_color: Color32,
    font_size: f32,
) {
    egui::Frame::new()
        .fill(bg)
        .stroke(egui::Stroke::new(1.0, border))
        .corner_radius(3)
        .inner_margin(egui::Margin::symmetric(6, 2))
        .show(ui, |ui| {
            let font_id = egui::FontId::new(font_size - 1.0, egui::FontFamily::Proportional);
            ui.label(
                egui::RichText::new(text.to_uppercase())
                    .font(font_id)
                    .color(text_color)
                    .strong(),
            );
        });
}

#[derive(Debug, Clone, Copy)]
pub(super) struct CanvasPalette {
    pub(super) is_dark: bool,
    pub(super) bg_canvas: Color32,
    pub(super) bg_zebra: Color32,
    pub(super) bg_sub_even: Color32,
    pub(super) bg_sub_odd: Color32,
    pub(super) bg_header: Color32,
    pub(super) bg_header_drag: Color32,
    pub(super) border_hairline: Color32,
    pub(super) border_parent_sep: Color32,
    pub(super) text_primary: Color32,
    pub(super) text_muted: Color32,
    pub(super) text_header: Color32,
    pub(super) accent_primary: Color32,
    pub(super) accent_selection: Color32,
    pub(super) tier1_root_bg: Color32,
    pub(super) tier1_root_border: Color32,
    pub(super) tier1_root_text: Color32,
    pub(super) tier1_lookup_bg: Color32,
    pub(super) tier1_lookup_border: Color32,
    pub(super) tier1_lookup_text: Color32,
    pub(super) tier1_sub_bg: Color32,
    pub(super) tier1_sub_border: Color32,
    pub(super) tier1_sub_text: Color32,
    pub(super) tier1_rollup_bg: Color32,
    pub(super) tier1_rollup_border: Color32,
    pub(super) tier1_rollup_text: Color32,
    pub(super) tier2_lookup_bg: Color32,
    pub(super) tier2_sub_bg: Color32,
    pub(super) tier2_rollup_bg: Color32,
    pub(super) currency_text: Color32,
    pub(super) number_text: Color32,
    pub(super) qty_text: Color32,
    pub(super) pct_text: Color32,
}

impl CanvasPalette {
    pub(super) fn from_ui(ui: &egui::Ui) -> Self {
        if ui.visuals().dark_mode {
            Self::dark()
        } else {
            Self::light()
        }
    }

    fn light() -> Self {
        Self {
            is_dark: false,
            bg_canvas: Color32::from_rgb(255, 255, 255),
            bg_zebra: Color32::from_rgb(248, 250, 252),
            bg_sub_even: Color32::from_rgb(255, 255, 255),
            bg_sub_odd: Color32::from_rgb(248, 250, 252),
            bg_header: Color32::from_rgb(241, 245, 249),
            bg_header_drag: Color32::from_rgb(219, 234, 254),
            border_hairline: Color32::from_rgb(226, 232, 240),
            border_parent_sep: Color32::from_rgb(203, 213, 225),
            text_primary: Color32::from_rgb(15, 23, 42),
            text_muted: Color32::from_rgb(100, 116, 139),
            text_header: Color32::from_rgb(51, 65, 85),
            accent_primary: Color32::from_rgb(15, 118, 110),
            accent_selection: Color32::from_rgb(37, 99, 235),
            tier1_root_bg: Color32::from_rgb(236, 253, 245),
            tier1_root_border: Color32::from_rgb(167, 243, 208),
            tier1_root_text: Color32::from_rgb(6, 95, 70),
            tier1_lookup_bg: Color32::from_rgb(245, 243, 255),
            tier1_lookup_border: Color32::from_rgb(221, 214, 254),
            tier1_lookup_text: Color32::from_rgb(91, 33, 182),
            tier1_sub_bg: Color32::from_rgb(239, 246, 255),
            tier1_sub_border: Color32::from_rgb(191, 219, 254),
            tier1_sub_text: Color32::from_rgb(30, 64, 175),
            tier1_rollup_bg: Color32::from_rgb(255, 251, 235),
            tier1_rollup_border: Color32::from_rgb(253, 230, 138),
            tier1_rollup_text: Color32::from_rgb(146, 64, 14),
            tier2_lookup_bg: Color32::from_rgb(250, 245, 255),
            tier2_sub_bg: Color32::from_rgb(248, 250, 252),
            tier2_rollup_bg: Color32::from_rgb(254, 252, 232),
            currency_text: Color32::from_rgb(4, 120, 87),
            number_text: Color32::from_rgb(30, 41, 59),
            qty_text: Color32::from_rgb(3, 105, 161),
            pct_text: Color32::from_rgb(2, 132, 199),
        }
    }

    fn dark() -> Self {
        Self {
            is_dark: true,
            bg_canvas: Color32::from_rgb(17, 19, 23),
            bg_zebra: Color32::from_rgb(24, 27, 33),
            bg_sub_even: Color32::from_rgb(20, 23, 29),
            bg_sub_odd: Color32::from_rgb(26, 30, 38),
            bg_header: Color32::from_rgb(24, 27, 33),
            bg_header_drag: Color32::from_rgb(30, 48, 64),
            border_hairline: Color32::from_rgb(38, 42, 50),
            border_parent_sep: Color32::from_rgb(55, 65, 81),
            text_primary: Color32::from_rgb(241, 245, 249),
            text_muted: Color32::from_rgb(148, 163, 184),
            text_header: Color32::from_rgb(52, 211, 153),
            accent_primary: Color32::from_rgb(16, 185, 129),
            accent_selection: Color32::from_rgb(56, 189, 248),
            tier1_root_bg: Color32::from_rgb(16, 75, 70),
            tier1_root_border: Color32::from_rgb(13, 148, 136),
            tier1_root_text: Color32::WHITE,
            tier1_lookup_bg: Color32::from_rgb(58, 28, 92),
            tier1_lookup_border: Color32::from_rgb(168, 85, 247),
            tier1_lookup_text: Color32::from_rgb(233, 213, 255),
            tier1_sub_bg: Color32::from_rgb(22, 50, 78),
            tier1_sub_border: Color32::from_rgb(14, 165, 233),
            tier1_sub_text: Color32::from_rgb(186, 230, 253),
            tier1_rollup_bg: Color32::from_rgb(66, 48, 16),
            tier1_rollup_border: Color32::from_rgb(245, 158, 11),
            tier1_rollup_text: Color32::from_rgb(254, 243, 199),
            tier2_lookup_bg: Color32::from_rgb(26, 20, 36),
            tier2_sub_bg: Color32::from_rgb(20, 24, 32),
            tier2_rollup_bg: Color32::from_rgb(28, 25, 20),
            currency_text: Color32::from_rgb(52, 211, 153),
            number_text: Color32::from_rgb(226, 232, 240),
            qty_text: Color32::from_rgb(186, 230, 253),
            pct_text: Color32::from_rgb(56, 189, 248),
        }
    }
}

pub(super) fn render_formatted_cell(
    ui: &mut egui::Ui,
    col_name: &str,
    val: &Value,
    density: CanvasDensity,
    palette: &CanvasPalette,
) {
    let font_size = density.font_size();
    if val.is_null() {
        ui.label(
            egui::RichText::new("null")
                .italics()
                .size(font_size)
                .color(palette.text_muted),
        );
        return;
    }

    if let Some(s) = val.as_str() {
        let s_lower = s.to_lowercase();
        if s_lower == "shipped"
            || s_lower == "delivered"
            || s_lower == "print"
            || s_lower == "active"
            || s_lower == "completed"
        {
            let (bg, border, fg) = if palette.is_dark {
                (
                    Color32::from_rgba_unmultiplied(16, 185, 129, 45),
                    Color32::from_rgb(52, 211, 153),
                    Color32::from_rgb(167, 243, 208),
                )
            } else {
                (
                    Color32::from_rgb(236, 253, 245),
                    Color32::from_rgb(16, 185, 129),
                    Color32::from_rgb(6, 95, 70),
                )
            };
            render_status_pill(ui, s, bg, border, fg, font_size);
        } else if s_lower == "processing" || s_lower == "hold" || s_lower == "in_progress" {
            let (bg, border, fg) = if palette.is_dark {
                (
                    Color32::from_rgba_unmultiplied(14, 165, 233, 45),
                    Color32::from_rgb(56, 189, 248),
                    Color32::from_rgb(186, 230, 253),
                )
            } else {
                (
                    Color32::from_rgb(239, 246, 255),
                    Color32::from_rgb(59, 130, 246),
                    Color32::from_rgb(30, 64, 175),
                )
            };
            render_status_pill(ui, s, bg, border, fg, font_size);
        } else if s_lower == "pending" || s_lower == "review" {
            let (bg, border, fg) = if palette.is_dark {
                (
                    Color32::from_rgba_unmultiplied(245, 158, 11, 45),
                    Color32::from_rgb(251, 191, 36),
                    Color32::from_rgb(254, 243, 199),
                )
            } else {
                (
                    Color32::from_rgb(255, 251, 235),
                    Color32::from_rgb(245, 158, 11),
                    Color32::from_rgb(146, 64, 14),
                )
            };
            render_status_pill(ui, s, bg, border, fg, font_size);
        } else if s_lower == "ng"
            || s_lower == "cancelled"
            || s_lower == "failed"
            || s_lower == "inactive"
        {
            let (bg, border, fg) = if palette.is_dark {
                (
                    Color32::from_rgba_unmultiplied(239, 68, 68, 45),
                    Color32::from_rgb(248, 113, 113),
                    Color32::from_rgb(254, 202, 202),
                )
            } else {
                (
                    Color32::from_rgb(254, 242, 242),
                    Color32::from_rgb(239, 68, 68),
                    Color32::from_rgb(153, 27, 27),
                )
            };
            render_status_pill(ui, s, bg, border, fg, font_size);
        } else if col_name.contains("date") || col_name.contains("time") {
            let font_id = egui::FontId::new(font_size - 1.0, egui::FontFamily::Monospace);
            ui.label(
                egui::RichText::new(s)
                    .font(font_id)
                    .color(palette.text_muted),
            );
        } else {
            ui.label(
                egui::RichText::new(s)
                    .size(font_size)
                    .color(palette.text_primary),
            );
        }
    } else if let Some(n) = val.as_f64() {
        let col_lower = col_name.to_lowercase();
        if col_lower.contains("price")
            || col_lower.contains("freight")
            || col_lower.contains("cost")
            || col_lower.contains("total")
            || col_lower.contains("usd")
            || col_lower.contains("arr")
            || col_lower.contains("mrr")
            || col_lower.contains("value")
        {
            let curr = format_currency(n);
            let font_id = egui::FontId::new(font_size, egui::FontFamily::Monospace);
            ui.label(
                egui::RichText::new(curr)
                    .font(font_id)
                    .color(palette.currency_text)
                    .strong(),
            );
        } else if col_lower.contains("pct")
            || col_lower.contains("discount")
            || col_lower.contains("margin")
            || col_lower.contains("churn")
        {
            let pct_val = if n <= 1.0 && n > 0.0 && col_lower.contains("discount") {
                n * 100.0
            } else {
                n
            };
            let font_id = egui::FontId::new(font_size, egui::FontFamily::Monospace);
            ui.label(
                egui::RichText::new(format!("{:.1}%", pct_val))
                    .font(font_id)
                    .color(palette.pct_text),
            );
        } else if col_lower.contains("quantity")
            || col_lower.contains("inventory")
            || col_lower.contains("count")
            || col_lower.contains("seats")
        {
            let font_id = egui::FontId::new(font_size, egui::FontFamily::Monospace);
            ui.label(
                egui::RichText::new(format!("{}", n as i64))
                    .font(font_id)
                    .color(palette.qty_text)
                    .strong(),
            );
        } else {
            let font_id = egui::FontId::new(font_size, egui::FontFamily::Monospace);
            ui.label(
                egui::RichText::new(format!("{n}"))
                    .font(font_id)
                    .color(palette.number_text),
            );
        }
    } else if let Some(b) = val.as_bool() {
        let text = if b { "TRUE" } else { "FALSE" };
        let color = if b {
            palette.currency_text
        } else {
            palette.text_muted
        };
        ui.label(egui::RichText::new(text).size(font_size).color(color));
    } else {
        ui.label(
            egui::RichText::new(val.to_string())
                .size(font_size)
                .color(palette.text_primary),
        );
    }
}
