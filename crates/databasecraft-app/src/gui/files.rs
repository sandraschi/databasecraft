//! Database files and connections: open, create, in-memory, Postgres, save copy, recent list.

use super::*;

impl DatabaseCraftGui {
    /// Share the active-database handle with other parts of the process (control port).
    pub fn with_shared_store(mut self, handle: SharedStore) -> Self {
        self.shared_store = Some(handle);
        self
    }

    /// Load the per-user recent-files list and save it on every successful open.
    pub fn with_persisted_recents(mut self) -> Self {
        self.persist_recents = true;
        if let Some(file) = recent::config_file() {
            self.recent_databases = recent::load_from(&file);
        }
        self
    }

    /// Set the label shown for the database the app was started with.
    pub fn with_db_label(mut self, label: impl Into<String>) -> Self {
        self.current_db_label = label.into();
        self
    }

    /// Replace the active database and reset every view that held data from the old one.
    pub fn switch_store(&mut self, store: Arc<DatabaseStore>, label: String) {
        self.store = store.clone();
        if let Some(handle) = &self.shared_store {
            match handle.write() {
                Ok(mut guard) => *guard = store,
                Err(e) => {
                    self.status_message = tlf!("Warning: control port still on previous database ({error})", "error" => e);
                }
            }
        }
        self.current_db_label = label;
        self.current_target = None;
        if let Ok(info) = self.store.engine_info() {
            if let Some(engine) = info["engine"].as_str() {
                if !engine.is_empty() {
                    self.engine_label = engine.to_string();
                }
            }
        }

        self.selected_table = None;
        self.table_rows = None;
        self.query_result = None;
        self.query_latency_ms = None;
        self.nlq_result = None;
        self.dedupe_result = None;
        self.synthetic_result = None;
        self.advisor_result = None;
        self.ingest_result = None;
        self.profiler_result = None;
        self.diagnostic_report = None;
        self.repair_report = None;
        self.schema_diff_result = None;
        self.search_result = None;
        self.search_table = None;
        self.history = Default::default();
        self.constructor_result = None;
        self.rag_results = None;
        self.export_preview = None;
        self.canvas_root_table = None;
        self.canvas_spec = None;
        self.canvas_result = None;
        self.canvas_relations = None;
        self.canvas_latency_ms = None;
        self.canvas_column_widths.clear();
        self.active_cell_edit = None;
        self.cell_undo_stack.clear();
        self.cell_redo_stack.clear();
        self.selected_cell = None;
        self.perspective_undo_stack.clear();
        self.perspective_redo_stack.clear();
        self.active_perspective_name = None;
        // A translation still running was for the old schema: drop its result.
        self.nlq_pending = None;
        self.nlq_started = None;
        self.nlq_write_confirmed = false;

        self.refresh_tables();
        self.refresh_saved_perspectives();
        if let Some(t) = self.selected_table.clone() {
            self.canvas_root_table = Some(t.clone());
            self.load_table_data(&t);
            self.init_canvas_for_table(&t);
        }
    }

    /// Open an existing SQLite / .dbcraft file. The file's journal mode is left alone.
    pub fn open_database_file(&mut self, path: &Path) -> Result<(), String> {
        let store = DatabaseStore::open_existing(path).map_err(
            |e| tlf!("Could not open {path}: {error}", "path" => path.display(), "error" => e),
        )?;
        let full = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let shown = display_path(&full);
        self.switch_store(Arc::new(store), shown.clone());
        self.current_target = Some(crate::connections::Target::Sqlite {
            path: shown.clone(),
        });
        self.remember_recent(&shown);
        self.status_message =
            tlf!("Opened {path} ({count} tables)", "path" => shown, "count" => self.tables.len());
        Ok(())
    }

    /// Create (or open) a database file at `path` in WAL mode.
    pub fn create_database_file(&mut self, path: &Path) -> Result<(), String> {
        let store = DatabaseStore::open(path).map_err(
            |e| tlf!("Could not create {path}: {error}", "path" => path.display(), "error" => e),
        )?;
        let full = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let shown = display_path(&full);
        self.switch_store(Arc::new(store), shown.clone());
        self.current_target = Some(crate::connections::Target::Sqlite {
            path: shown.clone(),
        });
        self.remember_recent(&shown);
        self.status_message = tlf!("Created database {path}", "path" => shown);
        Ok(())
    }

    /// Replace the active database with a fresh, empty in-memory one.
    pub fn new_in_memory_database(&mut self) -> Result<(), String> {
        let store = DatabaseStore::open_in_memory()
            .map_err(|e| tlf!("Could not create in-memory database: {error}", "error" => e))?;
        self.switch_store(Arc::new(store), "in-memory database".to_string());
        self.status_message = tl!(
            "New empty in-memory database (not on disk; use File > Save Copy As... to keep it)"
        );
        Ok(())
    }

    /// Connect to a PostgreSQL-compatible server and make it the active database.
    /// `conn` is a `postgres://` URL or a `key=value` string.
    pub fn connect_postgres(&mut self, conn: &str) -> Result<(), String> {
        let store = DatabaseStore::connect_postgres(conn).map_err(|e| e.to_string())?;
        let info = store.engine_info().unwrap_or(Value::Null);
        let engine = info["engine"].as_str().unwrap_or("postgres").to_string();
        let label = format!(
            "{engine}: {}",
            info["connection"].as_str().unwrap_or("server")
        );
        self.switch_store(Arc::new(store), label.clone());
        self.status_message = match info["dolt_version"].as_str() {
            Some(v) => tlf!(
                "Connected to {label} (Dolt {version}): version history is in the History view. {count} tables",
                "label" => label,
                "version" => v,
                "count" => self.tables.len()
            ),
            None => {
                tlf!("Connected to {label}. {count} tables", "label" => label, "count" => self.tables.len())
            }
        };
        if let Some(encrypted) = info["tls"].as_bool() {
            let state = if encrypted {
                tl!("Encrypted (TLS).")
            } else {
                tl!("Not encrypted.")
            };
            self.status_message = format!("{}. {state}", self.status_message);
        }
        Ok(())
    }

    /// Build a `key=value` connection string from the dialog fields (values quoted, so
    /// passwords with spaces or quotes work) with a 5 s connect timeout.
    pub fn pg_connection_string(&self) -> String {
        pg_conn_string(
            &self.pg_host,
            &self.pg_port,
            &self.pg_database,
            &self.pg_user,
            &self.pg_password,
            &self.pg_tls,
            &self.pg_ca_file,
        )
    }

    /// Encryption rows of the connect dialog; the CA file only where it is used.
    fn pg_tls_rows(&mut self, ui: &mut egui::Ui) {
        let modes = [
            ("", tl!("If the server offers it")),
            ("require", tl!("Always")),
            ("verify-full", tl!("Always, and check the certificate")),
            ("disable", tl!("Never")),
        ];
        let current = modes
            .iter()
            .find(|(mode, _)| *mode == self.pg_tls)
            .map_or(self.pg_tls.clone(), |(_, label)| label.to_string());
        ui.label(tl!("Encryption (TLS)"));
        egui::ComboBox::from_id_salt("pg_tls")
            .width(260.0)
            .selected_text(current)
            .show_ui(ui, |ui| {
                for (mode, label) in modes {
                    ui.selectable_value(&mut self.pg_tls, mode.to_string(), label);
                }
            });
        ui.end_row();
        if self.pg_tls.starts_with("verify") {
            ui.label(tl!("CA certificate file"));
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.pg_ca_file)
                        .hint_text(tl!("optional: PEM file of a private CA")),
                );
                if ui.button(tl!("Browse...")).clicked() {
                    let picked = rfd::FileDialog::new()
                        .add_filter("PEM", &["pem", "crt", "cer"])
                        .pick_file();
                    if let Some(path) = picked {
                        self.pg_ca_file = path.display().to_string();
                    }
                }
            });
            ui.end_row();
        }
    }

    pub(crate) fn show_pg_connect_dialog(&mut self, ctx: &egui::Context) {
        if !self.pg_dialog_open {
            return;
        }
        let mut open = true;
        let mut do_connect = false;
        egui::Window::new(tl!("Connect to PostgreSQL / Doltgres"))
            .id(egui::Id::unique("pg_connect_window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                egui::Grid::new("pg_connect_grid")
                    .num_columns(2)
                    .show(ui, |ui| {
                        ui.label(tl!("Host"));
                        ui.text_edit_singleline(&mut self.pg_host);
                        ui.end_row();
                        ui.label(tl!("Port"));
                        ui.text_edit_singleline(&mut self.pg_port);
                        ui.end_row();
                        ui.label(tl!("Database"));
                        ui.text_edit_singleline(&mut self.pg_database);
                        ui.end_row();
                        ui.label(tl!("User"));
                        ui.text_edit_singleline(&mut self.pg_user);
                        ui.end_row();
                        ui.label(tl!("Password"));
                        let resp = ui
                            .add(egui::TextEdit::singleline(&mut self.pg_password).password(true));
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            do_connect = true;
                        }
                        ui.end_row();
                        self.pg_tls_rows(ui);
                    });
                ui.label(tl!(
                    "Without encryption, others on the network can read the data: use that only on localhost or a trusted network. The password is not stored anywhere."
                ));
                if let Some(err) = &self.pg_error {
                    ui.colored_label(Color32::from_rgb(185, 28, 28), err);
                }
                if ui.button(tl!("Connect")).clicked() {
                    do_connect = true;
                }
            });
        if do_connect {
            let conn = self.pg_connection_string();
            match self.connect_postgres(&conn) {
                Ok(()) => {
                    self.current_target = Some(crate::connections::Target::Server {
                        host: self.pg_host.trim().to_string(),
                        port: self.pg_port.trim().to_string(),
                        database: self.pg_database.trim().to_string(),
                        user: self.pg_user.trim().to_string(),
                        tls: self.pg_tls.clone(),
                        ca_file: self.pg_ca_file.trim().to_string(),
                    });
                    self.pg_password.clear();
                    self.pg_error = None;
                    self.pg_dialog_open = false;
                    return;
                }
                Err(e) => self.pg_error = Some(e),
            }
        }
        if !open {
            self.pg_dialog_open = false;
            self.pg_password.clear();
            self.pg_error = None;
        }
    }

    /// Write a consistent copy of the active database to `path` (SQLite VACUUM INTO).
    pub fn save_copy_as(&mut self, path: &Path) -> Result<(), String> {
        if path.exists() {
            return Err(tlf!(
                "{path} already exists; VACUUM INTO will not overwrite a file",
                "path" => path.display()
            ));
        }
        let res = self.runtime.block_on(dispatch(
            Command::Backup {
                path: path.to_string_lossy().to_string(),
            },
            &self.store,
        ));
        if res["success"] == true {
            self.status_message = tlf!("Saved a copy to {path}", "path" => path.display());
            Ok(())
        } else {
            Err(tlf!(
                "Save copy failed: {error}",
                "error" => res["error"].as_str().map(str::to_string).unwrap_or_else(|| tl!("unknown error"))
            ))
        }
    }

    /// Native "Save" dialog, then [`save_copy_as`](Self::save_copy_as).
    pub fn dialog_save_copy_as(&mut self) {
        let picked = rfd::FileDialog::new()
            .set_title(tl!("Save Copy of Database As"))
            .set_file_name("copy.dbcraft")
            .add_filter(tl!("DatabaseCraft database"), &["dbcraft"])
            .add_filter(tl!("SQLite database"), &["sqlite", "db"])
            .save_file();
        if let Some(path) = picked {
            if let Err(msg) = self.save_copy_as(&path) {
                self.status_message = msg;
            }
        }
    }

    pub(crate) fn remember_recent(&mut self, path: &str) {
        recent::push(&mut self.recent_databases, path);
        if self.persist_recents {
            if let Some(file) = recent::config_file() {
                if let Err(e) = recent::save_to(&file, &self.recent_databases) {
                    eprintln!("[databasecraft] could not save recent list: {e}");
                }
            }
        }
    }

    /// Native "Open" dialog, then open the chosen file. Errors go to the status bar.
    pub fn dialog_open_database(&mut self) {
        let picked = rfd::FileDialog::new()
            .set_title(tl!("Open SQLite Database"))
            .add_filter(
                tl!("SQLite database"),
                &["sqlite", "sqlite3", "db", "db3", "dbcraft"],
            )
            .add_filter(tl!("All files"), &["*"])
            .pick_file();
        if let Some(path) = picked {
            if let Err(msg) = self.open_database_file(&path) {
                self.status_message = msg;
            }
        }
    }

    /// Native "Save" dialog for a new database file, then create it.
    pub fn dialog_new_database_file(&mut self) {
        let picked = rfd::FileDialog::new()
            .set_title(tl!("New Database File"))
            .set_file_name("untitled.dbcraft")
            .add_filter(tl!("DatabaseCraft database"), &["dbcraft"])
            .add_filter(tl!("SQLite database"), &["sqlite", "db"])
            .save_file();
        if let Some(path) = picked {
            if let Err(msg) = self.create_database_file(&path) {
                self.status_message = msg;
            }
        }
    }

    /// Open an entry of the recent list; drop it from the list if it is gone.
    pub fn open_recent(&mut self, path: &str) {
        if let Err(msg) = self.open_database_file(Path::new(path)) {
            self.recent_databases.retain(|p| p != path);
            if self.persist_recents {
                if let Some(file) = recent::config_file() {
                    let _ = recent::save_to(&file, &self.recent_databases);
                }
            }
            self.status_message = msg;
        }
    }

    /// Ctrl+S: save the current canvas under its perspective name, or ask for a name.
    pub fn save_perspective_snapshot(&mut self) {
        if self.canvas_spec.is_none() {
            self.status_message = "Nothing to save: open a table on the canvas first".to_string();
            return;
        }
        self.active_tab = ActiveTab::Canvas;
        match self.active_perspective_name.clone() {
            Some(name) => self.save_current_perspective(&name),
            None => self.save_perspective_open = true,
        }
    }
}

/// A `key=value` connection string (values quoted, so passwords with spaces or
/// quotes work) with a 5 s connect timeout. An empty password is left out.
pub(crate) fn pg_conn_string(
    host: &str,
    port: &str,
    database: &str,
    user: &str,
    password: &str,
    tls: &str,
    ca_file: &str,
) -> String {
    let q = |v: &str| format!("'{}'", v.replace('\\', "\\\\").replace('\'', "\\'"));
    let mut s = format!(
        "host={} port={} dbname={} user={} connect_timeout=5",
        q(host.trim()),
        q(port.trim()),
        q(database.trim()),
        q(user.trim())
    );
    if !password.is_empty() {
        s.push_str(&format!(" password={}", q(password)));
    }
    if !tls.is_empty() {
        s.push_str(&format!(" sslmode={}", q(tls)));
    }
    // Only a mode that checks the certificate has a use for the CA.
    if tls.starts_with("verify") && !ca_file.trim().is_empty() {
        s.push_str(&format!(" sslrootcert={}", q(ca_file.trim())));
    }
    s
}
