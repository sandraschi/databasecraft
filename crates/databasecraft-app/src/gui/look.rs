//! The skin: one state for the page and the shell's bars, the backdrop, and
//! the skin controls. The controls are those of craft-biz-ui; they are drawn
//! here because its skin names exist in English only.

use super::*;
use craft_biz_ui::menu::Item;
use craft_biz_ui::skins::{BackdropStyle, CardDecorStyle, SkinId};
use craft_biz_ui::theme;
use databasecraft_core::i18n;

/// A skin, frame or backdrop name in the interface language.
fn named(english: &str) -> String {
    i18n::t(i18n::active(), english)
}

impl DatabaseCraftGui {
    /// Give the whole window this skin: egui's visuals and the shell's tokens.
    /// Runs before the shell draws, so menu bar, sidebar and status bar follow.
    pub fn paint_skin(&self, ctx: &egui::Context) {
        self.skin.apply_to_ctx(ctx);
        theme::set_tokens(ctx, self.skin.palette().tokens());
    }

    /// The status bar's Light/Dark switch belongs to the shell. When it was
    /// used since the last frame, change to the skin's light or dark partner.
    pub(crate) fn follow_shell_dark(&mut self, dark: bool) {
        let before = self.last_shell_dark.replace(dark);
        if before.is_some_and(|b| b != dark) && self.skin.skin.is_light() == dark {
            self.skin.toggle_daylight();
        }
    }

    /// The backdrop behind the page: moving at about 8 frames a second, or one
    /// still picture when "Animate backdrop" is off.
    pub(crate) fn paint_page_backdrop(&self, ui: &egui::Ui) {
        let animate = self.skin.animate_backdrop && self.skin.backdrop.animated();
        let time = if animate {
            ui.ctx().input(|i| i.time) as f32
        } else {
            skins::FROZEN_BACKDROP_TIME
        };
        skins::paint_backdrop(
            ui,
            &self.skin.palette(),
            self.skin.backdrop,
            time,
            0.5,
            self.skin.backdrop_intensity,
        );
        if animate {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(120));
        }
    }

    /// A page of text and tables on a solid sheet, so that nothing has to be
    /// read against the backdrop. Pages made of cards need none.
    pub(crate) fn on_page(&mut self, ui: &mut egui::Ui, page: fn(&mut Self, &mut egui::Ui)) {
        egui::Frame::new()
            .fill(self.skin.palette().tokens().canvas)
            .corner_radius(6.0)
            .inner_margin(10.0)
            .show(ui, |ui| page(self, ui));
    }

    /// View > Interface Theme.
    pub(crate) fn skin_menu(&self) -> Vec<Item> {
        SkinId::ALL
            .iter()
            .map(|&s| {
                Item::action(named(s.label()), &format!("skin.{s:?}")).checked(self.skin.skin == s)
            })
            .collect()
    }

    /// Next skin, and the switch between light and dark.
    pub(crate) fn skin_buttons(&mut self, ui: &mut egui::Ui) {
        let name = named(self.skin.skin.short_label());
        if ui
            .button(tlf!("Skin: {skin}", "skin" => name))
            .on_hover_text(tl!(
                "Cycle DJCraft-inspired cockpit skin (also in LLM & Settings)",
            ))
            .clicked()
        {
            self.skin.select(self.skin.skin.next());
        }
        if skins::theme_toggle_button(ui, self.skin.skin.is_light()) {
            self.skin.toggle_daylight();
        }
    }

    /// Settings: skin, card frame and backdrop.
    pub(crate) fn skin_settings(&mut self, ui: &mut egui::Ui) {
        let palette = self.skin.palette();
        let state = &mut self.skin;
        let weak = |text: String| {
            egui::RichText::new(text)
                .size(12.5)
                .color(palette.text_secondary)
        };
        skins::skin_card(ui, &palette, |ui| {
            ui.label(
                egui::RichText::new(tl!("Cockpit Skin & Visuals (DJCraft Engine)"))
                    .strong()
                    .size(15.0)
                    .color(palette.text_primary),
            );
            ui.label(weak(tl!(
                "Choose a studio palette and card frame style. Daylight Studio keeps >= 7:1 contrast.",
            )));
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                for skin in SkinId::ALL {
                    let button =
                        egui::Button::new(named(skin.label())).selected(state.skin == skin);
                    if ui.add(button).clicked() {
                        state.select(skin);
                    }
                }
            });
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(weak(tl!("Card frame:")));
                for decor in CardDecorStyle::ALL {
                    if ui
                        .selectable_label(state.decor == decor, named(decor.label()))
                        .clicked()
                    {
                        state.decor = decor;
                        state.save();
                    }
                }
            });
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(weak(tl!("Backdrop (DJCraft underlay):")));
                for backdrop in BackdropStyle::ALL {
                    if ui
                        .selectable_label(state.backdrop == backdrop, named(backdrop.label()))
                        .clicked()
                    {
                        state.backdrop = backdrop;
                        state.save();
                    }
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let label = ui.label(weak(tl!("Backdrop intensity:")));
                let slider =
                    egui::Slider::new(&mut state.backdrop_intensity, 0.2..=2.0).show_value(false);
                if ui.add(slider).labelled_by(label.id).changed() {
                    state.save();
                }
                ui.label(weak(format!("{:.1}x", state.backdrop_intensity)));
            });
            if ui
                .checkbox(&mut state.animate_backdrop, tl!("Animate backdrop"))
                .on_hover_text(tl!(
                    "Animated backdrops repaint the central panel on a loop. Uncheck to freeze one still frame.",
                ))
                .changed()
            {
                state.save();
            }
            ui.label(weak(tl!(
                "Picking a palette also applies its recommended frame and backdrop.",
            )));
        });
    }
}
