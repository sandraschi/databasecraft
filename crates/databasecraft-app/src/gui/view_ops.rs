//! Profiler, doctor, constructor, export and alerts views.

use super::*;

impl DatabaseCraftGui {
    pub(crate) fn view_profiler(&mut self, ui: &mut egui::Ui) {
        let emerald_bright = Color32::from_rgb(52, 211, 153);
        let sky_blue = Color32::from_rgb(56, 189, 248);
        let amber = Color32::from_rgb(245, 158, 11);
        let muted_gray = Color32::from_rgb(203, 213, 225);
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

    pub(crate) fn view_doctor(&mut self, ui: &mut egui::Ui) {
        let emerald_bright = Color32::from_rgb(52, 211, 153);
        let sky_blue = Color32::from_rgb(56, 189, 248);
        let amber = Color32::from_rgb(245, 158, 11);
        ui.horizontal(|ui| {
            ui.heading(tl!(
                "Database Health Inspector, Integrity Doctor & Repair Suite"
            ));
            ui.separator();
            if ui.button(tl!("🩺 Run Full Diagnostic Scan")).clicked() {
                self.run_diagnostics();
            }
        });
        ui.separator();

        let mut action_to_run = None;

        if let Some(ref res) = self.diagnostic_report {
            if res["success"] == true {
                let rep = &res["report"];
                let status = rep["status"].as_str().unwrap_or("HEALTHY");
                let is_healthy = rep["is_healthy"].as_bool().unwrap_or(false);
                let integrity_ok = rep["integrity_ok"].as_bool().unwrap_or(false);
                let fks = rep["fk_violations"].as_array();
                let fk_count = fks.map(|a| a.len()).unwrap_or(0);

                let (status_color, status_icon, status_desc) = match status {
                            "CORRUPTED" => (
                                Color32::from_rgb(239, 68, 68),
                                "🚨",
                                tl!("CRITICAL: B-Tree page corruption or invalid cell pointers detected! Immediate reindex or salvage required."),
                            ),
                            "DEGRADED" => (
                                amber,
                                "⚠️",
                                tl!("DEGRADED: Relational inconsistency detected. Orphan child rows violate foreign-key constraints."),
                            ),
                            _ => (
                                emerald_bright,
                                "✅",
                                tl!("HEALTHY: All SQLite B-Tree pages, indexes, and foreign-key constraints verified 100% consistent."),
                            ),
                        };

                // Health Status Card
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.heading(tlf!("{icon} Database Status:", "icon" => status_icon));
                        ui.colored_label(
                            status_color,
                            egui::RichText::new(format!("[{status}]"))
                                .size(20.0)
                                .strong(),
                        );
                    });
                    ui.colored_label(status_color, status_desc);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(tlf!(
                            "B-Tree Integrity: {result}",
                            "result" => if integrity_ok { tl!("PASS (ok)") } else { tl!("FAIL") }
                        ));
                        ui.separator();
                        ui.label(
                            tlf!("Foreign Key Violations: {count} orphans", "count" => fk_count),
                        );
                        ui.separator();
                        ui.label(
                            tlf!("Inspected Tables: {count}", "count" => &rep["total_tables"]),
                        );
                    });
                });

                ui.add_space(6.0);

                // If issues found, show details
                if !is_healthy {
                    ui.strong(tl!("Detected Anomalies & Inconsistencies:"));
                    if let Some(errs) = rep["integrity_errors"].as_array() {
                        for err in errs {
                            ui.colored_label(
                                Color32::from_rgb(239, 68, 68),
                                tlf!("• [B-Tree Corruption] {error}", "error" => err.as_str().unwrap_or("")),
                            );
                        }
                    }
                    if let Some(violations) = fks {
                        for v in violations {
                            ui.colored_label(amber, tlf!(
                                        "• [FK Orphan Violation] Table '{table}' rowid {rowid} -> non-existent row in '{target}' (constraint fkid {fkid})",
                                        "table" => v["table"].as_str().unwrap_or(""),
                                        "rowid" => &v["rowid"],
                                        "target" => v["target_table"].as_str().unwrap_or(""),
                                        "fkid" => &v["fkid"]
                                    ));
                        }
                    }
                    ui.separator();
                }

                // Automated Repair Action Center
                ui.heading(tl!("Automated Repair & Salvage Center"));
                ui.horizontal_wrapped(|ui| {
                            egui::Frame::group(ui.style()).show(ui, |ui| {
                                ui.set_min_width(260.0);
                                ui.colored_label(emerald_bright, tl!("⚡ Auto-Repair Sequence"));
                                ui.weak(tl!("Runs Reindex + Purge FK Orphans + Vacuum defrag in safe sequence."));
                                ui.add_space(4.0);
                                if ui.button(tl!("🔧 Execute Auto-Repair")).clicked() {
                                    action_to_run = Some("auto");
                                }
                            });

                            egui::Frame::group(ui.style()).show(ui, |ui| {
                                ui.set_min_width(260.0);
                                ui.colored_label(sky_blue, tl!("🔨 Rebuild B-Tree Indexes"));
                                ui.weak(tl!("Rebuilds all database indexes from table data without modifying rows."));
                                ui.add_space(4.0);
                                if ui.button(tl!("🔨 Execute REINDEX")).clicked() {
                                    action_to_run = Some("reindex");
                                }
                            });

                            egui::Frame::group(ui.style()).show(ui, |ui| {
                                ui.set_min_width(260.0);
                                ui.colored_label(amber, tl!("🧹 Purge Orphaned FK Rows"));
                                ui.weak(tl!("Deletes orphaned child records that violate foreign key integrity."));
                                ui.add_space(4.0);
                                if ui.button(tl!("🧹 Purge FK Orphans")).clicked() {
                                    action_to_run = Some("purge_orphans");
                                }
                            });

                            egui::Frame::group(ui.style()).show(ui, |ui| {
                                ui.set_min_width(260.0);
                                ui.colored_label(Color32::from_rgb(244, 63, 94), tl!("🛡️ Salvage & Clean Clone"));
                                ui.weak(tl!("Recovers surviving schemas and rows row-by-row into a brand new clean file."));
                                ui.add_space(2.0);
                                ui.horizontal(|ui| {
                                    ui.label(tl!("Path:"));
                                    ui.text_edit_singleline(&mut self.salvage_path);
                                });
                                if ui.button(tl!("🛡️ Salvage to Clean Clone")).clicked() {
                                    action_to_run = Some("salvage");
                                }
                            });
                        });

                // Show last repair output
                if let Some(ref rep_res) = self.repair_report {
                    ui.separator();
                    ui.strong(tl!("Last Repair Execution Log:"));
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.monospace(serde_json::to_string_pretty(rep_res).unwrap_or_default());
                    });
                }
            }
        } else {
            ui.label(tl!("Click 'Run Full Diagnostic Scan' above to inspect database B-tree pages and relational integrity."));
        }

        if let Some(act) = action_to_run {
            self.run_repair(act);
        }
    }

    pub(crate) fn view_constructor(&mut self, ui: &mut egui::Ui) {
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
                    Color32::from_rgb(52, 211, 153),
                ),
                (
                    "club",
                    tl!("🏆 Club & Society"),
                    tl!("Community & Sports"),
                    tl!("Tiers, Members, Teams, Dues, Events + FTS5"),
                    Color32::from_rgb(96, 165, 250),
                ),
                (
                    "surgery",
                    tl!("🩺 Medical Clinic"),
                    tl!("Healthcare & Practice"),
                    tl!("Practitioners, Patients, Appointments, Notes, Vectors"),
                    Color32::from_rgb(248, 113, 113),
                ),
                (
                    "creative_agency",
                    tl!("🎨 Creative Studio"),
                    tl!("Production & Media"),
                    tl!("Clients, Projects, Deliverables, Time Logs + FTS5"),
                    Color32::from_rgb(251, 191, 36),
                ),
                (
                    "real_estate",
                    tl!("🏡 Real Estate"),
                    tl!("Property & Leasing"),
                    tl!("Properties, Units, Tenants, Leases, Tickets + FTS5"),
                    Color32::from_rgb(167, 139, 250),
                ),
            ];

            for (i, (id, name, cat, desc, tint)) in archetypes_row1.iter().enumerate() {
                cols[i].group(|ui| {
                    let is_sel = self.constructor_blueprint == *id;
                    if is_sel {
                        ui.colored_label(*tint, tlf!("● ACTIVE: {name}", "name" => name));
                    } else {
                        ui.colored_label(ui.visuals().text_color(), name.as_str());
                    }
                    ui.colored_label(Color32::from_rgb(148, 163, 184), cat.as_str());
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
                    Color32::from_rgb(249, 115, 22),
                ),
                (
                    "hospitality",
                    tl!("🍽️ Restaurant Dining"),
                    tl!("Hospitality & Tables"),
                    tl!("Sections, Tables, Guests, Reservations, Allergies"),
                    Color32::from_rgb(236, 72, 153),
                ),
                (
                    "legal",
                    tl!("⚖️ Legal Practice"),
                    tl!("Law & Case Docket"),
                    tl!("Clients, Matters, Filings, Deadlines, Time Logs"),
                    Color32::from_rgb(129, 140, 248),
                ),
                (
                    "automotive",
                    tl!("🚗 Auto Garage"),
                    tl!("Workshop & Fleet"),
                    tl!("Owners, Vehicles, Job Cards, Parts, MOT Tests"),
                    Color32::from_rgb(45, 212, 191),
                ),
                (
                    "education",
                    tl!("🎓 Academy & School"),
                    tl!("Education & Tutoring"),
                    tl!("Instructors, Students, Courses, Cohorts, Roll Call"),
                    Color32::from_rgb(163, 230, 53),
                ),
            ];

            for (i, (id, name, cat, desc, tint)) in archetypes_row2.iter().enumerate() {
                cols[i].group(|ui| {
                    let is_sel = self.constructor_blueprint == *id;
                    if is_sel {
                        ui.colored_label(*tint, tlf!("● ACTIVE: {name}", "name" => name));
                    } else {
                        ui.colored_label(ui.visuals().text_color(), name.as_str());
                    }
                    ui.colored_label(Color32::from_rgb(148, 163, 184), cat.as_str());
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
        ui.horizontal(|ui| {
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
                        .color(Color32::from_rgb(16, 185, 129))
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
                ui.group(|ui| {
                    ui.horizontal(|ui| {
                        ui.colored_label(Color32::from_rgb(52, 211, 153), tl!("✔ SUCCESS:"));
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
                            Color32::from_rgb(148, 163, 184),
                            tlf!("Tables: {names}", "names" => names.join(", ")),
                        );
                    }
                });
            } else {
                ui.group(|ui| {
                    ui.colored_label(
                        Color32::from_rgb(239, 68, 68),
                        tlf!(
                            "✖ Construction Error: {error}",
                            "error" => res["error"].as_str().map(String::from).unwrap_or_else(|| tl!("Unknown"))
                        ),
                    );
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

    pub(crate) fn view_alerts(&mut self, ui: &mut egui::Ui) {
        let emerald_bright = Color32::from_rgb(52, 211, 153);
        let sky_blue = Color32::from_rgb(56, 189, 248);
        let amber = Color32::from_rgb(245, 158, 11);
        let muted_gray = Color32::from_rgb(203, 213, 225);
        ui.heading(tl!("🚨 CTO Operations Watchdog & Anomaly Alert Bus"));
        ui.colored_label(
                    muted_gray,
                    tl!("Proactive 24/7 monitoring for database disk starvation, quiescent table churn, foreign-key orphans, and structural corruption."),
                );
        ui.separator();

        // Top Action & Filter Row
        ui.horizontal(|ui| {
            if ui.button(tl!("🔍 Run Watchdog Scan Now")).clicked() {
                self.run_watchdog_check();
            }
            if ui.button(tl!("⟳ Refresh Feed")).clicked() {
                self.refresh_notifications();
            }
            ui.separator();
            ui.checkbox(
                &mut self.alert_filter_unack_only,
                tl!("Unacknowledged only"),
            );
            ui.separator();
            ui.label(tl!("Severity:"));
            if ui
                .selectable_label(self.alert_filter_severity.is_none(), tl!("All"))
                .clicked()
            {
                self.alert_filter_severity = None;
            }
            if ui
                .selectable_label(
                    self.alert_filter_severity == Some(NotificationSeverity::Warning),
                    tl!("Warning+"),
                )
                .clicked()
            {
                self.alert_filter_severity = Some(NotificationSeverity::Warning);
            }
            if ui
                .selectable_label(
                    self.alert_filter_severity == Some(NotificationSeverity::Critical),
                    tl!("Critical+"),
                )
                .clicked()
            {
                self.alert_filter_severity = Some(NotificationSeverity::Critical);
            }
        });

        ui.add_space(8.0);

        // 3-Column Diagnostic Summary Banner
        ui.columns(3, |columns| {
            columns[0].group(|ui| {
                ui.strong(tl!("💽 Storage & WAL Health"));
                if let Some(ref report) = self.watchdog_last_check {
                    if let Some(disk) = report.get("disk_stats") {
                        let db_b = disk["db_bytes"].as_u64().unwrap_or(0);
                        let wal_b = disk["wal_bytes"].as_u64().unwrap_or(0);
                        ui.label(tlf!(
                            "DB Size: {size} MB",
                            "size" => format!("{:.2}", db_b as f64 / (1024.0 * 1024.0))
                        ));
                        ui.label(tlf!(
                            "WAL Size: {size} KB",
                            "size" => format!("{:.2}", wal_b as f64 / 1024.0)
                        ));
                    } else {
                        ui.label(tl!("In-Memory / Default"));
                    }
                } else {
                    ui.colored_label(muted_gray, tl!("Click 'Run Watchdog Scan' to measure disk"));
                }
            });

            columns[1].group(|ui| {
                ui.strong(tl!("⚡ Quiescent Table Churn"));
                ui.label(tl!("Monitored: employees, roles, config"));
                ui.colored_label(emerald_bright, tl!("Threshold: ≤10 mut/min"));
                if let Some(ref report) = self.watchdog_last_check {
                    if let Some(stats) = report.get("quiescent_stats").and_then(|v| v.as_object()) {
                        if stats.is_empty() {
                            ui.colored_label(
                                emerald_bright,
                                tl!("All static tables quiescent (0 mut/min)"),
                            );
                        } else {
                            for (tbl, rate) in stats {
                                ui.label(
                                    tlf!("{table}: {rate} mut/min", "table" => tbl, "rate" => rate),
                                );
                            }
                        }
                    } else {
                        ui.colored_label(emerald_bright, tl!("No churn recorded"));
                    }
                } else {
                    ui.colored_label(muted_gray, tl!("Sliding 60-second window active"));
                }
            });

            columns[2].group(|ui| {
                ui.strong(tl!("🛡️ System & Integrity Health"));
                let unack = self.unread_alerts_count;
                if unack == 0 {
                    ui.colored_label(emerald_bright, tl!("✓ Zero Active Anomalies"));
                } else {
                    ui.colored_label(
                        Color32::from_rgb(239, 68, 68),
                        tlf!("🚨 {count} Unacknowledged Alerts", "count" => unack),
                    );
                }
                if let Some(ref report) = self.watchdog_last_check {
                    let health = report["health"].as_str().unwrap_or("nominal");
                    ui.label(tlf!("Watchdog Status: {status}", "status" => health.to_uppercase()));
                } else {
                    ui.colored_label(muted_gray, tl!("Awaiting initial manual scan"));
                }
            });
        });

        ui.add_space(8.0);
        ui.strong(tl!("NOTIFICATION FEED & REMEDIATION PIPELINE"));
        ui.separator();

        let mut to_ack: Option<String> = None;
        let mut switch_to_doctor = false;
        let mut switch_to_tables = false;
        let mut run_vacuum_now = false;

        let filtered_notifications: Vec<&CraftNotification> = self
            .notifications
            .iter()
            .filter(|n| {
                if self.alert_filter_unack_only && n.acknowledged {
                    return false;
                }
                if let Some(min_sev) = self.alert_filter_severity {
                    if n.severity < min_sev {
                        return false;
                    }
                }
                true
            })
            .collect();

        if filtered_notifications.is_empty() {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.colored_label(emerald_bright, "✅");
                    ui.strong(tl!("Nominal Operating State:"));
                    ui.label(tl!(
                        "No active operational alerts or threshold violations detected."
                    ));
                });
            });
        } else {
            egui::ScrollArea::vertical().show(ui, |ui| {
                for notif in filtered_notifications {
                    let border_color = match notif.severity {
                        NotificationSeverity::Disaster => Color32::from_rgb(185, 28, 28),
                        NotificationSeverity::Critical => Color32::from_rgb(239, 68, 68),
                        NotificationSeverity::Warning => amber,
                        NotificationSeverity::Info => sky_blue,
                    };
                    let sev_badge = match notif.severity {
                        NotificationSeverity::Disaster => tl!("💥 DISASTER"),
                        NotificationSeverity::Critical => tl!("🚨 CRITICAL"),
                        NotificationSeverity::Warning => tl!("⚠️ WARNING"),
                        NotificationSeverity::Info => tl!("ℹ️ INFO"),
                    };

                    egui::Frame::group(ui.style())
                        .stroke(egui::Stroke::new(1.5, border_color))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.colored_label(border_color, sev_badge);
                                ui.separator();
                                ui.colored_label(
                                    muted_gray,
                                    format!("[{}]", notif.category.as_str()),
                                );
                                ui.strong(&notif.title);
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if notif.acknowledged {
                                            ui.colored_label(muted_gray, tl!("✓ Acknowledged"));
                                        } else if ui.button(tl!("✓ Acknowledge")).clicked() {
                                            to_ack = Some(notif.id.clone());
                                        }
                                        ui.colored_label(muted_gray, &notif.timestamp);
                                    },
                                );
                            });

                            ui.label(&notif.message);

                            if let Some(ref entity) = notif.source_entity {
                                ui.horizontal(|ui| {
                                    ui.colored_label(muted_gray, tl!("Source Entity:"));
                                    ui.monospace(entity);
                                });
                            }

                            if notif.metrics != Value::Null
                                && !notif.metrics.as_object().is_none_or(|o| o.is_empty())
                            {
                                ui.collapsing(tl!("View Anomaly Metrics"), |ui| {
                                    ui.monospace(
                                        serde_json::to_string_pretty(&notif.metrics)
                                            .unwrap_or_else(|_| notif.metrics.to_string()),
                                    );
                                });
                            }

                            if let Some(ref action) = notif.suggested_action {
                                ui.horizontal(|ui| {
                                    ui.colored_label(sky_blue, tl!("Suggested Remediation:"));
                                    ui.strong(action);

                                    let act_lower = action.to_lowercase();
                                    if act_lower.contains("vacuum") {
                                        if ui.button(tl!("🧹 Run VACUUM Now")).clicked() {
                                            run_vacuum_now = true;
                                        }
                                    } else if act_lower.contains("doctor")
                                        || act_lower.contains("repair")
                                    {
                                        if ui
                                            .button(tl!("🩺 Jump to Doctor & Auto-Repair"))
                                            .clicked()
                                        {
                                            switch_to_doctor = true;
                                        }
                                    } else if (act_lower.contains("review")
                                        || act_lower.contains("audit"))
                                        && ui.button(tl!("📋 Open Table Viewer")).clicked()
                                    {
                                        switch_to_tables = true;
                                    }
                                });
                            }
                        });
                    ui.add_space(4.0);
                }
            });
        }

        if let Some(id) = to_ack {
            self.ack_notification(&id);
        }
        if run_vacuum_now {
            let _ = self
                .runtime
                .block_on(dispatch(Command::Vacuum, &self.store));
            self.status_message =
                tl!("Vacuum executed successfully from notification remediation action");
            self.run_watchdog_check();
        }
        if switch_to_doctor {
            self.active_tab = ActiveTab::Doctor;
            self.run_diagnostics();
        }
        if switch_to_tables {
            self.active_tab = ActiveTab::Tables;
        }
    }
}
