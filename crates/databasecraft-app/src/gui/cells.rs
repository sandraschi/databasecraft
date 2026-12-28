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

pub(super) fn mix_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let blend = |x: u8, y: u8| ((x as f32) * (1.0 - t) + (y as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        blend(a.r(), b.r()),
        blend(a.g(), b.g()),
        blend(a.b(), b.b()),
        255,
    )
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
    pub(super) accent_ok: Color32,
    pub(super) accent_info: Color32,
    pub(super) accent_warn: Color32,
    pub(super) accent_danger: Color32,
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
    pub(super) fn from_skin(p: &skins::SkinPalette) -> Self {
        let is_dark = !p.is_light;
        let bg_canvas = p.canvas;
        let bg_zebra = mix_color(p.canvas, p.card_fill, 0.55);
        let bg_sub_even = mix_color(p.canvas, p.chassis, 0.35);
        let bg_sub_odd = mix_color(p.canvas, p.card_fill, 0.72);
        let bg_header = p.card_fill;
        let bg_header_drag = mix_color(p.card_fill, p.accent_a, 0.24);
        let border_hairline = p.card_border;
        let border_parent_sep = mix_color(p.card_border, p.text_secondary, 0.38);

        let tier_bg_t = if is_dark { 0.22 } else { 0.14 };
        let tier_border_t = if is_dark { 0.62 } else { 0.45 };
        let tier_text_t = if is_dark { 0.75 } else { 0.65 };
        let tier2_t = if is_dark { 0.10 } else { 0.08 };

        let lookup_accent = mix_color(p.accent_a, p.accent_b, 0.55);

        Self {
            is_dark,
            bg_canvas,
            bg_zebra,
            bg_sub_even,
            bg_sub_odd,
            bg_header,
            bg_header_drag,
            border_hairline,
            border_parent_sep,
            text_primary: p.text_primary,
            text_muted: p.text_secondary,
            text_header: if is_dark { p.accent_ok } else { p.text_primary },
            accent_primary: p.accent_ok,
            accent_selection: p.accent_a,
            accent_ok: p.accent_ok,
            accent_info: p.accent_a,
            accent_warn: p.accent_warn,
            accent_danger: p.accent_b,
            tier1_root_bg: mix_color(p.card_fill, p.accent_ok, tier_bg_t),
            tier1_root_border: mix_color(p.card_border, p.accent_ok, tier_border_t),
            tier1_root_text: mix_color(p.text_primary, p.accent_ok, tier_text_t),
            tier1_lookup_bg: mix_color(p.card_fill, lookup_accent, tier_bg_t),
            tier1_lookup_border: mix_color(p.card_border, lookup_accent, tier_border_t),
            tier1_lookup_text: mix_color(p.text_primary, lookup_accent, tier_text_t),
            tier1_sub_bg: mix_color(p.card_fill, p.accent_a, tier_bg_t),
            tier1_sub_border: mix_color(p.card_border, p.accent_a, tier_border_t),
            tier1_sub_text: mix_color(p.text_primary, p.accent_a, tier_text_t),
            tier1_rollup_bg: mix_color(p.card_fill, p.accent_warn, tier_bg_t),
            tier1_rollup_border: mix_color(p.card_border, p.accent_warn, tier_border_t),
            tier1_rollup_text: mix_color(p.text_primary, p.accent_warn, tier_text_t),
            tier2_lookup_bg: mix_color(p.canvas, lookup_accent, tier2_t),
            tier2_sub_bg: mix_color(p.canvas, p.accent_a, tier2_t),
            tier2_rollup_bg: mix_color(p.canvas, p.accent_warn, tier2_t),
            currency_text: p.accent_ok,
            number_text: p.text_primary,
            qty_text: mix_color(p.text_primary, p.accent_a, 0.55),
            pct_text: p.accent_a,
        }
    }

    pub(super) fn pill_colors(&self, accent: Color32) -> (Color32, Color32, Color32) {
        if self.is_dark {
            (
                Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 45),
                accent,
                mix_color(accent, self.text_primary, 0.55),
            )
        } else {
            (
                mix_color(self.bg_canvas, accent, 0.14),
                accent,
                mix_color(accent, self.text_primary, 0.45),
            )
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
            let (bg, border, fg) = palette.pill_colors(palette.accent_ok);
            render_status_pill(ui, s, bg, border, fg, font_size);
        } else if s_lower == "processing" || s_lower == "hold" || s_lower == "in_progress" {
            let (bg, border, fg) = palette.pill_colors(palette.accent_info);
            render_status_pill(ui, s, bg, border, fg, font_size);
        } else if s_lower == "pending" || s_lower == "review" {
            let (bg, border, fg) = palette.pill_colors(palette.accent_warn);
            render_status_pill(ui, s, bg, border, fg, font_size);
        } else if s_lower == "ng"
            || s_lower == "cancelled"
            || s_lower == "failed"
            || s_lower == "inactive"
        {
            let (bg, border, fg) = palette.pill_colors(palette.accent_danger);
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
