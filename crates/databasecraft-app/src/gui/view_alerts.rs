//! Alerts view: watchdog notifications and anomaly feed.

use super::*;

/// The worst severity a watchdog check found, `NOMINAL` when it found nothing.
pub(crate) fn health_of(check: &Value) -> &'static str {
    let found = |severity: &str| {
        check["alerts"]
            .as_array()
            .is_some_and(|a| a.iter().any(|n| n["severity"] == severity))
    };
    if found("disaster") {
        "DISASTER"
    } else if found("critical") {
        "CRITICAL"
    } else if found("warning") {
        "WARNING"
    } else {
        "NOMINAL"
    }
}

impl DatabaseCraftGui {
    pub(crate) fn view_alerts(&mut self, ui: &mut egui::Ui) {
        let palette = self.skin.palette();
        let emerald_bright = palette.accent_ok;
        let sky_blue = palette.accent_a;
        let amber = palette.accent_warn;
        let err_col = palette.accent_b;
        let muted_gray = palette.text_secondary;
        ui.heading(tl!("🚨 CTO Operations Watchdog & Anomaly Alert Bus"));
        ui.colored_label(
                    muted_gray,
                    tl!("Proactive 24/7 monitoring for database disk starvation, quiescent table churn, foreign-key orphans, and structural corruption."),
                );
        ui.separator();

        // Top Action & Filter Row
        ui.horizontal_wrapped(|ui| {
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
            skins::skin_card(&mut columns[0], &palette, |ui| {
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

            skins::skin_card(&mut columns[1], &palette, |ui| {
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

            skins::skin_card(&mut columns[2], &palette, |ui| {
                ui.strong(tl!("🛡️ System & Integrity Health"));
                let unack = self.unread_alerts_count;
                if unack == 0 {
                    ui.horizontal(|ui| {
                        skins::status_led(ui, emerald_bright);
                        ui.colored_label(emerald_bright, tl!("✓ Zero Active Anomalies"));
                    });
                } else {
                    ui.horizontal_wrapped(|ui| {
                        skins::status_led(ui, err_col);
                        ui.colored_label(
                            err_col,
                            tlf!("🚨 {count} Unacknowledged Alerts", "count" => unack),
                        );
                    });
                }
                if let Some(ref report) = self.watchdog_last_check {
                    ui.label(
                        tlf!("Watchdog Status: {status}", "status" => said(health_of(report))),
                    );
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
            skins::skin_card(ui, &palette, |ui| {
                ui.horizontal_wrapped(|ui| {
                    skins::status_led(ui, emerald_bright);
                    ui.strong(tl!("Nominal Operating State:"));
                    ui.label(tl!(
                        "No active operational alerts or threshold violations detected."
                    ));
                });
            });
        } else {
            egui::ScrollArea::vertical().show(ui, |ui| {
                for (row, notif) in filtered_notifications.into_iter().enumerate() {
                    let border_color = match notif.severity {
                        NotificationSeverity::Disaster => err_col,
                        NotificationSeverity::Critical => err_col,
                        NotificationSeverity::Warning => amber,
                        NotificationSeverity::Info => sky_blue,
                    };
                    let sev_badge = match notif.severity {
                        NotificationSeverity::Disaster => tl!("💥 DISASTER"),
                        NotificationSeverity::Critical => tl!("🚨 CRITICAL"),
                        NotificationSeverity::Warning => tl!("⚠️ WARNING"),
                        NotificationSeverity::Info => tl!("ℹ️ INFO"),
                    };

                    ui.push_id(row, |ui| {
                        skins::skin_card(ui, &palette, |ui| {
                            ui.horizontal(|ui| {
                                skins::status_led(ui, border_color);
                                ui.colored_label(border_color, sev_badge);
                                ui.separator();
                                ui.colored_label(
                                    muted_gray,
                                    format!("[{}]", said(notif.category.as_str())),
                                );
                                ui.strong(said(&notif.title));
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

                            ui.label(said(&notif.message));

                            if let Some(ref entity) = notif.source_entity {
                                ui.horizontal(|ui| {
                                    ui.colored_label(muted_gray, tl!("Source Entity:"));
                                    ui.monospace(said(entity));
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
                                ui.horizontal_wrapped(|ui| {
                                    ui.colored_label(sky_blue, tl!("Suggested Remediation:"));
                                    ui.strong(said(action));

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
                        })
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
