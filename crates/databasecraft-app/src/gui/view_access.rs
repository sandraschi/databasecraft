//! File > Import Access Database: the dialog, the background import and its report.

use super::*;
use databasecraft_store::access_import::{import_access, ImportReport, IssueLevel, LegacyObject};
use std::sync::mpsc;

/// Dialog fields, the running import and the report window.
#[derive(Default)]
pub struct AccessImport {
    pub open: bool,
    pub source: String,
    pub target: String,
    /// Cleared after every import and when the dialog closes; never saved.
    pub password: String,
    pub error: Option<String>,
    pub pending: Option<mpsc::Receiver<Result<ImportReport, String>>>,
    pub report_open: bool,
    pub report: Option<(ImportReport, Vec<LegacyObject>)>,
}

impl DatabaseCraftGui {
    /// Set the Access file and suggest a target of the same name beside it.
    pub fn set_access_source(&mut self, path: &Path) {
        self.access.source = path.display().to_string();
        self.access.target = path.with_extension("dbcraft").display().to_string();
        self.access.error = None;
    }

    /// Run the import on its own thread; [`poll_access_import`](Self::poll_access_import)
    /// picks up the result.
    pub fn start_access_import(&mut self) {
        let source = self.access.source.trim().to_string();
        let target = self.access.target.trim().to_string();
        if self.access.pending.is_some() || source.is_empty() || target.is_empty() {
            return;
        }
        let password = Some(self.access.password.clone()).filter(|p| !p.is_empty());
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let result = import_access(Path::new(&source), Path::new(&target), password.as_deref());
            // Translated on the window's thread, which knows the language.
            let _ = tx.send(result.map_err(|e| e.to_string()));
        });
        self.access.error = None;
        self.access.pending = Some(rx);
    }

    /// Open the new database and its report once the import is done.
    pub(crate) fn poll_access_import(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.access.pending else {
            return;
        };
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(150));
                return;
            }
            Err(mpsc::TryRecvError::Disconnected) => Err(tl!("the import stopped unexpectedly")),
        };
        self.access.pending = None;
        let opened = result
            .map_err(|e| said(&e))
            .and_then(|report| self.open_database_file(Path::new(&report.target)));
        match opened {
            Ok(()) => {
                self.access.open = false;
                self.access.password.clear();
                self.show_access_report();
            }
            // The password stays, so a wrong path or target does not ask for it again.
            Err(e) => self.access.error = Some(e),
        }
    }

    /// Show the import report kept in the open database, if it has one.
    pub fn show_access_report(&mut self) {
        match self.store.access_import() {
            Ok(Some(found)) => {
                self.access.report = Some(found);
                self.access.report_open = true;
            }
            Ok(None) => {
                self.status_message = tl!("This database was not imported from Access.");
            }
            Err(e) => self.status_message = said(&e.to_string()),
        }
    }

    pub(crate) fn access_windows(&mut self, ctx: &egui::Context) {
        self.poll_access_import(ctx);
        if self.access.open {
            self.access_dialog(ctx);
        }
        if self.access.report_open {
            self.access_report_window(ctx);
        }
    }

    fn access_dialog(&mut self, ctx: &egui::Context) {
        let busy = self.access.pending.is_some();
        let mut open = true;
        let mut start = false;
        let mut picked = None;
        egui::Window::new(tl!("Import Access Database"))
            .id(egui::Id::unique("access_import_window"))
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_width(520.0);
                ui.label(tl!(
                    "Copies the tables, keys and relationships of an .mdb or .accdb file into a new database. The Access file is not changed."
                ));
                ui.add_space(6.0);
                ui.add_enabled_ui(!busy, |ui| {
                    egui::Grid::new("access_import_grid")
                        .num_columns(2)
                        .show(ui, |ui| {
                            ui.label(tl!("Access file"));
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.access.source)
                                        .desired_width(270.0),
                                );
                                if ui.button(tl!("Browse...")).clicked() {
                                    picked = rfd::FileDialog::new()
                                        .add_filter("Microsoft Access", &["accdb", "mdb"])
                                        .pick_file();
                                }
                            });
                            ui.end_row();
                            ui.label(tl!("New database file"));
                            ui.add(
                                egui::TextEdit::singleline(&mut self.access.target)
                                    .desired_width(270.0),
                            );
                            ui.end_row();
                            ui.label(tl!("Password"));
                            ui.add(
                                egui::TextEdit::singleline(&mut self.access.password)
                                    .password(true)
                                    .hint_text(tl!("only if the Access file has one"))
                                    .desired_width(270.0),
                            );
                            ui.end_row();
                        });
                });
                if let Some(e) = &self.access.error {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let ready =
                        !self.access.source.trim().is_empty() && !self.access.target.trim().is_empty();
                    start = ui
                        .add_enabled(ready && !busy, egui::Button::new(tl!("Import")))
                        .clicked();
                    if busy {
                        ui.spinner();
                        ui.label(tl!("Importing..."));
                    }
                });
            });
        if let Some(path) = picked {
            self.set_access_source(&path);
        }
        if start {
            self.start_access_import();
        }
        // A running import cannot be stopped halfway, so its window stays.
        if !open && !busy {
            self.access.open = false;
            self.access.password.clear();
            self.access.error = None;
        }
    }

    fn access_report_window(&mut self, ctx: &egui::Context) {
        let Some((report, legacy)) = &self.access.report else {
            return;
        };
        let mut open = true;
        egui::Window::new(tl!("Access Import Report"))
            .id(egui::Id::unique("access_report_window"))
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .open(&mut open)
            .default_width(640.0)
            .default_height(480.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        report_body(ui, report, legacy);
                    });
            });
        self.access.report_open = open;
    }
}

fn report_body(ui: &mut egui::Ui, report: &ImportReport, legacy: &[LegacyObject]) {
    let rows: usize = report.tables.iter().map(|t| t.rows).sum();
    ui.label(&report.source);
    ui.strong(tlf!(
        "Imported: {tables}, {rows}, {relationships}",
        "tables" => tln!("{n} table", "{n} tables", report.tables.len()),
        "rows" => tln!("{n} row", "{n} rows", rows),
        "relationships" => tln!("{n} relationship", "{n} relationships", report.relationships)
    ));
    if report.issues.is_empty() {
        ui.label(tl!("Everything in the tables was carried over exactly."));
    }
    for (level, title) in [
        (IssueLevel::Error, tl!("Problems")),
        (IssueLevel::Skipped, tl!("Not imported")),
        (IssueLevel::Changed, tl!("Imported in a changed form")),
    ] {
        let issues: Vec<_> = report.issues.iter().filter(|i| i.level == level).collect();
        if issues.is_empty() {
            continue;
        }
        ui.add_space(8.0);
        ui.heading(title);
        for i in issues {
            ui.horizontal_wrapped(|ui| {
                ui.strong(said(&i.object));
                ui.label(said(&i.message));
            });
        }
    }
    let screens = report.forms.len() + report.reports.len() + report.macros.len();
    if screens > 0 {
        ui.add_space(8.0);
        ui.heading(tl!("Stays in Access"));
        for (title, names) in [
            (tl!("Forms"), &report.forms),
            (tl!("Reports"), &report.reports),
            (tl!("Macros"), &report.macros),
        ] {
            if !names.is_empty() {
                ui.label(format!("{title}: {}", names.join(", ")));
            }
        }
    }
    if !legacy.is_empty() {
        ui.add_space(8.0);
        ui.heading(tl!("Saved queries and VBA code"));
        ui.label(tl!(
            "Kept as text to read and copy. They do not run here: Access SQL and VBA differ from SQLite."
        ));
        for (n, o) in legacy.iter().enumerate() {
            egui::CollapsingHeader::new(&o.name)
                .id_salt(("access_legacy", n))
                .show(ui, |ui| {
                    // Editing a borrowed str is impossible: selectable, not changeable.
                    ui.add(
                        egui::TextEdit::multiline(&mut o.content.as_str())
                            .code_editor()
                            .desired_width(f32::INFINITY),
                    );
                });
        }
    }
}
