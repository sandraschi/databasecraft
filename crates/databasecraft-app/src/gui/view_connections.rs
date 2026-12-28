//! Connections view: databases saved by name, opened with one click and
//! checked all at once. Passwords are never saved.

use super::*;
use crate::connections::{self, SavedConnection, Target};

/// Result of the last check of one saved connection.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ConnCheck {
    pub(crate) ok: bool,
    pub(crate) summary: String,
}

impl DatabaseCraftGui {
    /// Load the per-user saved connections and save them on every change.
    pub fn with_persisted_connections(mut self) -> Self {
        self.connections_file = connections::config_file();
        if let Some(file) = &self.connections_file {
            self.saved_connections = connections::load_from(file);
        }
        self
    }

    fn store_connections(&mut self) {
        if let Some(file) = &self.connections_file {
            if let Err(e) = connections::save_to(file, &self.saved_connections) {
                self.status_message =
                    tlf!("Could not save the connections list: {error}", "error" => e);
            }
        }
    }

    /// Save the open database under `name` (replaces an entry of that name).
    pub fn save_current_connection(&mut self, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err(tl!("Give the connection a name first."));
        }
        let target = self.current_target.clone().ok_or_else(|| {
            tl!("This database cannot be saved: it is in memory. Use File > Save Copy As... first.")
        })?;
        connections::upsert(
            &mut self.saved_connections,
            SavedConnection {
                name: name.to_string(),
                target,
            },
        );
        self.store_connections();
        self.status_message = tlf!("Saved connection '{name}'", "name" => name);
        Ok(())
    }

    /// Pick a database file and add it to the list without opening it.
    fn add_connection_file(&mut self) {
        let picked = rfd::FileDialog::new()
            .set_title(tl!("Add database file"))
            .add_filter(
                tl!("SQLite database"),
                &["sqlite", "sqlite3", "db", "db3", "dbcraft"],
            )
            .add_filter(tl!("All files"), &["*"])
            .pick_file();
        if let Some(path) = picked {
            let full = std::fs::canonicalize(&path).unwrap_or(path);
            let target = Target::Sqlite {
                path: display_path(&full),
            };
            let name = target.suggested_name();
            connections::upsert(
                &mut self.saved_connections,
                SavedConnection { name, target },
            );
            self.store_connections();
        }
    }

    /// Open a saved connection. A file opens at once; a server opens the
    /// Connect dialog filled in, because the password is not saved.
    pub fn open_saved_connection(&mut self, name: &str) {
        let Some(conn) = self
            .saved_connections
            .iter()
            .find(|c| c.name == name)
            .cloned()
        else {
            return;
        };
        match conn.target {
            Target::Sqlite { path } => {
                if let Err(msg) = self.open_database_file(Path::new(&path)) {
                    self.status_message = msg;
                }
            }
            Target::Server {
                host,
                port,
                database,
                user,
                tls,
                ca_file,
            } => {
                self.pg_host = host;
                self.pg_port = port;
                self.pg_database = database;
                self.pg_user = user;
                self.pg_tls = tls;
                self.pg_ca_file = ca_file;
                self.pg_password.clear();
                self.pg_error = None;
                self.pg_dialog_open = true;
            }
        }
    }

    /// Check one saved connection: reachable, how many tables, and for a file
    /// the Doctor's verdict. Reads only.
    pub fn check_saved_connection(&mut self, name: &str) {
        let Some(conn) = self
            .saved_connections
            .iter()
            .find(|c| c.name == name)
            .cloned()
        else {
            return;
        };
        let result = check_target(&conn.target);
        self.conn_checks.insert(conn.name, result);
    }

    pub fn check_all_connections(&mut self) {
        let names: Vec<String> = self
            .saved_connections
            .iter()
            .map(|c| c.name.clone())
            .collect();
        for name in &names {
            self.check_saved_connection(name);
        }
        let bad = self.conn_checks.values().filter(|c| !c.ok).count();
        self.status_message = tlf!(
            "Checked {count} connections, {bad} with problems",
            "count" => names.len(),
            "bad" => bad
        );
    }

    pub(crate) fn view_connections(&mut self, ui: &mut egui::Ui) {
        ui.heading(tl!("Connections"));
        ui.label(tl!(
            "Databases you use often, saved by name. Open one with a click, or check them all at once. Passwords are never saved: opening a server asks for it."
        ));
        ui.add_space(6.0);

        ui.horizontal_wrapped(|ui| {
            ui.label(tl!("Save the open database as:"));
            if self.conn_new_name.is_empty() {
                if let Some(t) = &self.current_target {
                    self.conn_new_name = t.suggested_name();
                }
            }
            ui.add(egui::TextEdit::singleline(&mut self.conn_new_name).desired_width(180.0));
            let can_save = self.current_target.is_some();
            let save = ui
                .add_enabled(can_save, egui::Button::new(tl!("Save")))
                .on_disabled_hover_text(tl!(
                    "The open database is in memory. Use File > Save Copy As... first."
                ));
            if save.clicked() {
                let name = self.conn_new_name.clone();
                match self.save_current_connection(&name) {
                    Ok(()) => self.conn_new_name.clear(),
                    Err(msg) => self.status_message = msg,
                }
            }
            ui.separator();
            if ui.button(tl!("Add database file...")).clicked() {
                self.add_connection_file();
            }
            if ui
                .add_enabled(
                    !self.saved_connections.is_empty(),
                    egui::Button::new(tl!("Check all")),
                )
                .clicked()
            {
                self.check_all_connections();
            }
        });
        ui.separator();

        if self.saved_connections.is_empty() {
            ui.label(tl!(
                "No saved connections yet. Open a database and save it above, or add a database file."
            ));
            return;
        }

        let palette = self.skin.palette();
        let mut open: Option<String> = None;
        let mut check: Option<String> = None;
        let mut remove: Option<String> = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            egui::Grid::new("saved_connections_grid")
                .num_columns(5)
                .striped(true)
                .spacing([16.0, 6.0])
                .show(ui, |ui| {
                    ui.strong(tl!("Name"));
                    ui.strong(tl!("Kind"));
                    ui.strong(tl!("Where"));
                    ui.strong(tl!("Last check"));
                    ui.label("");
                    ui.end_row();
                    for conn in &self.saved_connections {
                        let is_open = self.current_target.as_ref() == Some(&conn.target);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(&conn.name).strong());
                            if is_open {
                                ui.weak(tl!("(open)"));
                            }
                        });
                        ui.label(match conn.target {
                            Target::Sqlite { .. } => tl!("SQLite file"),
                            Target::Server { .. } => tl!("Server"),
                        });
                        ui.label(conn.target.describe());
                        match self.conn_checks.get(&conn.name) {
                            Some(c) => {
                                let col = if c.ok {
                                    palette.accent_ok
                                } else {
                                    palette.accent_b
                                };
                                ui.horizontal(|ui| {
                                    skins::status_led(ui, col);
                                    ui.colored_label(
                                        col,
                                        format!("{} {}", if c.ok { "✓" } else { "✗" }, c.summary),
                                    );
                                });
                            }
                            None => {
                                ui.weak(tl!("not checked"));
                            }
                        }
                        ui.horizontal(|ui| {
                            if ui.button(tl!("Open")).clicked() {
                                open = Some(conn.name.clone());
                            }
                            if ui.button(tl!("Check")).clicked() {
                                check = Some(conn.name.clone());
                            }
                            if ui
                                .button(tl!("Remove"))
                                .on_hover_text(tl!(
                                    "Removes the entry from this list. The database itself is not touched."
                                ))
                                .clicked()
                            {
                                remove = Some(conn.name.clone());
                            }
                        });
                        ui.end_row();
                    }
                });
        });

        if let Some(name) = open {
            self.open_saved_connection(&name);
        }
        if let Some(name) = check {
            self.check_saved_connection(&name);
        }
        if let Some(name) = remove {
            connections::remove(&mut self.saved_connections, &name);
            self.conn_checks.remove(&name);
            self.store_connections();
        }
    }
}

/// Reach the target read-only and summarise what is there.
fn check_target(target: &Target) -> ConnCheck {
    let fail = |summary: String| ConnCheck { ok: false, summary };
    match target {
        Target::Sqlite { path } => {
            if !Path::new(path).is_file() {
                return fail(tl!("file not found"));
            }
            let store = match DatabaseStore::open_existing(path) {
                Ok(s) => s,
                Err(e) => return fail(tlf!("cannot open: {error}", "error" => e)),
            };
            let tables = store.list_tables().map(|t| t.len()).unwrap_or(0);
            let health = match store.diagnose() {
                Ok(r) if r.status == "CORRUPTED" => {
                    return fail(tl!("the file is damaged (see Doctor)"))
                }
                Ok(r) if !r.fk_violations.is_empty() => {
                    tln!("{n} broken row", "{n} broken rows", r.fk_violations.len())
                }
                Ok(_) => tl!("no problems"),
                Err(e) => return fail(tlf!("check failed: {error}", "error" => e)),
            };
            ConnCheck {
                ok: true,
                summary: format!("{}, {}", tln!("{n} table", "{n} tables", tables), health),
            }
        }
        Target::Server {
            host,
            port,
            database,
            user,
            tls,
            ca_file,
        } => {
            let conn = super::files::pg_conn_string(host, port, database, user, "", tls, ca_file);
            match DatabaseStore::connect_postgres(&conn) {
                Ok(store) => {
                    let tables = store.list_tables().map(|t| t.len()).unwrap_or(0);
                    ConnCheck {
                        ok: true,
                        summary: tlf!(
                            "reachable, {tables}",
                            "tables" => tln!("{n} table", "{n} tables", tables)
                        ),
                    }
                }
                Err(e) => fail(tlf!(
                    "could not connect without a password: {error}",
                    "error" => e
                )),
            }
        }
    }
}
