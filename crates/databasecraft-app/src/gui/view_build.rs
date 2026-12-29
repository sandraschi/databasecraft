//! Constructor (blueprint database builder) and Cross-Craft export views.

use super::*;

impl DatabaseCraftGui {
    pub(crate) fn view_constructor(&mut self, ui: &mut egui::Ui) {
        let palette = self.skin.palette();
        let mut do_construct = false;
        ui.horizontal(|ui| {
            ui.heading(tl!("🏗️ Turnkey Domain Database Constructor"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(tl!("⟳ Refresh Blueprints")).clicked() {
                    self.load_blueprints();
                }
            });
        });
        ui.label(
                    tl!("Instantly construct battle-tested, relational schemas for common organizational patterns with foreign keys, multi-column indexes, full-text search (FTS5), vector embeddings, and realistic starter seeds.")
                );
        ui.separator();

        ui.columns(5, |cols| {
            let archetypes_row1 = [
                (
                    "small_business",
                    tl!("🏢 Small Business"),
                    tl!("Commerce & Trade"),
                    tl!("Customers, Products, Invoices, Items, Payments + FTS5"),
                    palette.accent_ok,
                ),
                (
                    "club",
                    tl!("🏆 Club & Society"),
                    tl!("Community & Sports"),
                    tl!("Tiers, Members, Teams, Dues, Events + FTS5"),
                    palette.accent_a,
                ),
                (
                    "surgery",
                    tl!("🩺 Medical Clinic"),
                    tl!("Healthcare & Practice"),
                    tl!("Practitioners, Patients, Appointments, Notes, Vectors"),
                    palette.accent_b,
                ),
                (
                    "creative_agency",
                    tl!("🎨 Creative Studio"),
                    tl!("Production & Media"),
                    tl!("Clients, Projects, Deliverables, Time Logs + FTS5"),
                    palette.accent_warn,
                ),
                (
                    "real_estate",
                    tl!("🏡 Real Estate"),
                    tl!("Property & Leasing"),
                    tl!("Properties, Units, Tenants, Leases, Tickets + FTS5"),
                    mix_color(palette.accent_a, palette.accent_b, 0.5),
                ),
            ];

            for (i, (id, name, cat, desc, tint)) in archetypes_row1.iter().enumerate() {
                skins::skin_card(&mut cols[i], &palette, |ui| {
                    let is_sel = self.constructor_blueprint == *id;
                    if is_sel {
                        ui.horizontal_wrapped(|ui| {
                            skins::status_led(ui, *tint);
                            ui.colored_label(*tint, tlf!("● ACTIVE: {name}", "name" => name));
                        });
                    } else {
                        ui.colored_label(palette.text_primary, name.as_str());
                    }
                    ui.colored_label(palette.text_secondary, cat.as_str());
                    ui.add_space(3.0);
                    ui.label(desc.as_str());
                    ui.add_space(4.0);
                    if ui
                        .selectable_label(
                            is_sel,
                            if is_sel {
                                tl!("Selected")
                            } else {
                                tl!("Choose")
                            },
                        )
                        .clicked()
                    {
                        self.constructor_blueprint = id.to_string();
                    }
                });
            }
        });

        ui.add_space(6.0);

        ui.columns(5, |cols| {
            let archetypes_row2 = [
                (
                    "field_service",
                    tl!("🔧 Field Service"),
                    tl!("Contractors & Trades"),
                    tl!("Accounts, Technicians, Work Orders, Parts, Invoices"),
                    palette.accent_warn,
                ),
                (
                    "hospitality",
                    tl!("🍽️ Restaurant Dining"),
                    tl!("Hospitality & Tables"),
                    tl!("Sections, Tables, Guests, Reservations, Allergies"),
                    palette.accent_b,
                ),
                (
                    "legal",
                    tl!("⚖️ Legal Practice"),
                    tl!("Law & Case Docket"),
                    tl!("Clients, Matters, Filings, Deadlines, Time Logs"),
                    mix_color(palette.accent_a, palette.accent_b, 0.4),
                ),
                (
                    "automotive",
                    tl!("🚗 Auto Garage"),
                    tl!("Workshop & Fleet"),
                    tl!("Owners, Vehicles, Job Cards, Parts, MOT Tests"),
                    palette.accent_a,
                ),
                (
                    "education",
                    tl!("🎓 Academy & School"),
                    tl!("Education & Tutoring"),
                    tl!("Instructors, Students, Courses, Cohorts, Roll Call"),
                    palette.accent_ok,
                ),
            ];

            for (i, (id, name, cat, desc, tint)) in archetypes_row2.iter().enumerate() {
                skins::skin_card(&mut cols[i], &palette, |ui| {
                    let is_sel = self.constructor_blueprint == *id;
                    if is_sel {
                        ui.horizontal_wrapped(|ui| {
                            skins::status_led(ui, *tint);
                            ui.colored_label(*tint, tlf!("● ACTIVE: {name}", "name" => name));
                        });
                    } else {
                        ui.colored_label(palette.text_primary, name.as_str());
                    }
                    ui.colored_label(palette.text_secondary, cat.as_str());
                    ui.add_space(3.0);
                    ui.label(desc.as_str());
                    ui.add_space(4.0);
                    if ui
                        .selectable_label(
                            is_sel,
                            if is_sel {
                                tl!("Selected")
                            } else {
                                tl!("Choose")
                            },
                        )
                        .clicked()
                    {
                        self.constructor_blueprint = id.to_string();
                    }
                });
            }
        });

        ui.add_space(8.0);
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.strong(tl!("Configuration Options:"));
            ui.checkbox(
                &mut self.constructor_seed,
                tl!("Seed Realistic Starter Records"),
            );
            ui.checkbox(
                &mut self.constructor_search,
                tl!("Enable FTS5 Full-Text & Vector Search Tables"),
            );
            ui.add_space(20.0);
            if ui
                .button(
                    egui::RichText::new(tl!("🚀 Construct Blueprint Now"))
                        .color(palette.accent_ok)
                        .strong(),
                )
                .clicked()
            {
                do_construct = true;
            }
        });
        ui.separator();

        if let Some(ref res) = self.constructor_result {
            if res["success"] == true {
                let c = &res["construction"];
                skins::skin_card(ui, &palette, |ui| {
                    ui.horizontal(|ui| {
                        skins::status_led(ui, palette.accent_ok);
                        ui.colored_label(palette.accent_ok, tl!("✔ SUCCESS:"));
                        ui.strong(tlf!(
                            "Constructed Blueprint '{name}' ({id})",
                            "name" => c["blueprint_name"].as_str().unwrap_or(""),
                            "id" => c["blueprint_id"].as_str().unwrap_or("")
                        ));
                    });
                    ui.horizontal(|ui| {
                        ui.label(tlf!(
                            "• Tables Created: {count}",
                            "count" => c["tables_created"].as_array().map(|a| a.len()).unwrap_or(0)
                        ));
                        ui.label(tlf!(
                            "• Indexes Created: {count}",
                            "count" => c["indexes_created"]
                                .as_array()
                                .map(|a| a.len())
                                .unwrap_or(0)
                        ));
                        ui.label(tlf!(
                            "• Starter Records Seeded: {count}",
                            "count" => &c["sample_records_seeded"]
                        ));
                    });
                    if let Some(tbls) = c["tables_created"].as_array() {
                        let names: Vec<&str> = tbls.iter().filter_map(|v| v.as_str()).collect();
                        ui.colored_label(
                            palette.text_secondary,
                            tlf!("Tables: {names}", "names" => names.join(", ")),
                        );
                    }
                });
            } else {
                skins::skin_card(ui, &palette, |ui| {
                    ui.horizontal(|ui| {
                        skins::status_led(ui, palette.accent_b);
                        ui.colored_label(
                            palette.accent_b,
                            tlf!(
                                "✖ Construction Error: {error}",
                                "error" => res["error"].as_str().map(String::from).unwrap_or_else(|| tl!("Unknown"))
                            ),
                        );
                    });
                });
            }
        } else {
            ui.label(tl!("Select a domain archetype above and click 'Construct Blueprint Now' to create the schema and starter records."));
        }

        if do_construct {
            self.construct_database();
        }
    }

    pub(crate) fn view_export(&mut self, ui: &mut egui::Ui) {
        ui.heading(tl!("Cross-Craft Multi-App Data Merge"));
        ui.separator();

        ui.horizontal(|ui| {
            ui.label(tl!("Target Application:"));
            ui.selectable_value(
                &mut self.export_target,
                ExportTarget::DesignCraft,
                "DesignCraft",
            );
            ui.selectable_value(
                &mut self.export_target,
                ExportTarget::DeckCraft,
                "DeckCraft",
            );
            ui.selectable_value(
                &mut self.export_target,
                ExportTarget::WordCraft,
                "WordCraft",
            );
            ui.selectable_value(
                &mut self.export_target,
                ExportTarget::GridCraft,
                "GridCraft",
            );
            ui.selectable_value(&mut self.export_target, ExportTarget::PdfCraft, "PdfCraft");

            if ui.button(tl!("🚀 Generate Merge Payload")).clicked() {
                self.generate_export();
            }
        });

        ui.separator();
        if let Some(ref res) = self.export_preview {
            egui::ScrollArea::both().show(ui, |ui| {
                ui.monospace(serde_json::to_string_pretty(res).unwrap_or_else(|_| res.to_string()));
            });
        }
    }
}
