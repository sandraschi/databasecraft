//! History view: commits, differences, who changed a cell, and tables as they were,
//! on Doltgres servers. Reads only, except switching the branch and committing, which
//! asks first.

use super::*;
use databasecraft_core::history::{self, HistoryQuery, WORKING};

/// What the right-hand side shows.
#[derive(Default)]
pub enum Detail {
    #[default]
    None,
    /// Changed tables between two versions; `rows` once a table is opened.
    Diff {
        title: String,
        tables: Value,
        rows: Option<Value>,
    },
    Row(Value),
    AsOf(Value),
}

#[derive(Default)]
pub struct HistoryState {
    /// Cleared to read branches and commits again on the next frame.
    pub loaded: bool,
    pub branches: Value,
    pub log: Value,
    pub from: String,
    pub to: String,
    pub as_of_table: Option<String>,
    pub as_of_at: String,
    pub message: String,
    pub confirm_commit: bool,
    pub detail: Detail,
    pub error: Option<String>,
}

/// A click, applied after drawing.
enum Act {
    Reload,
    Switch(String),
    AskCommit,
    Commit,
    CancelCommit,
    Compare {
        from: String,
        to: String,
        title: String,
    },
    OpenTable(String),
    OpenRow {
        table: String,
        key: serde_json::Map<String, Value>,
    },
    ShowAsOf,
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

fn short_hash(v: &Value) -> String {
    text(v).chars().take(8).collect()
}

/// Date to the minute; the server sends milliseconds.
fn minute(v: &Value) -> String {
    text(v).chars().take(16).collect()
}

fn cell(v: &Value) -> String {
    let s = match v {
        Value::Null => return "NULL".into(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    if s.chars().count() > 80 {
        s.chars().take(80).chain(['\u{2026}']).collect()
    } else {
        s
    }
}

fn key_text(key: &Value) -> String {
    key.as_object()
        .into_iter()
        .flatten()
        .map(|(k, v)| format!("{k} = {}", cell(v)))
        .collect::<Vec<_>>()
        .join(", ")
}

fn change_label(kind: &Value, palette: &skins::SkinPalette) -> (Color32, String) {
    match text(kind) {
        "added" => (palette.accent_ok, tl!("added")),
        "removed" => (palette.accent_b, tl!("deleted")),
        "dropped" => (palette.accent_b, tl!("table dropped")),
        "modified" => (palette.accent_warn, tl!("changed")),
        other => (palette.accent_warn, other.to_string()),
    }
}

fn commit_text(c: &Value) -> String {
    if c.is_null() {
        tl!("not committed yet")
    } else {
        format!(
            "{}, {}: {}",
            text(&c["author"]),
            minute(&c["date"]),
            text(&c["message"])
        )
    }
}

fn cells_ui(ui: &mut egui::Ui, change: &Value) {
    let kind = text(&change["change"]);
    ui.indent("cells", |ui| {
        for c in list(&change["cells"]) {
            let column = text(&c["column"]);
            ui.label(match kind {
                "added" => format!("{column}: {}", cell(&c["to"])),
                "removed" => format!("{column}: {}", cell(&c["from"])),
                _ => format!("{column}: {} \u{2192} {}", cell(&c["from"]), cell(&c["to"])),
            });
        }
    });
}

impl DatabaseCraftGui {
    fn ask_history(&mut self, query: HistoryQuery) -> Option<Value> {
        let res = self
            .runtime
            .block_on(dispatch(Command::History { query }, &self.store));
        if res["success"] == true {
            self.history.error = None;
            return Some(res);
        }
        self.history.error = Some(said(res["error"].as_str().unwrap_or("?")));
        None
    }

    fn load_history(&mut self) {
        self.history.loaded = true;
        self.history.branches = Value::Null;
        self.history.log = Value::Null;
        if let Some(b) = self.ask_history(HistoryQuery::Branches) {
            self.history.branches = b;
            let log = HistoryQuery::Log {
                at: None,
                table: None,
                limit: None,
            };
            self.history.log = self.ask_history(log).unwrap_or(Value::Null);
        }
    }

    pub(crate) fn view_history(&mut self, ui: &mut egui::Ui) {
        ui.heading(tl!("History"));
        ui.label(tl!(
            "Who changed what, and when: every commit, the rows it changed, and tables as they were on an earlier day. Works on Doltgres servers, which keep every version."
        ));
        ui.add_space(4.0);
        if !self.history.loaded {
            self.load_history();
        }
        let mut act = None;
        if self.history.branches.is_null() {
            if self.store.dialect() == databasecraft_store::SqlDialect::Sqlite {
                ui.label(tl!(
                    "The open database keeps no history. Connect to a Doltgres server with File > Connect to PostgreSQL / Doltgres."
                ));
            } else if let Some(e) = &self.history.error {
                ui.colored_label(self.skin.palette().accent_b, e);
                if ui.button(tl!("Refresh")).clicked() {
                    act = Some(Act::Reload);
                }
            }
        } else {
            self.history_top(ui, &mut act);
            ui.separator();
            if let Some(e) = &self.history.error {
                ui.colored_label(self.skin.palette().accent_b, e);
            }
            ui.columns(2, |cols| {
                let (left, right) = cols.split_at_mut(1);
                egui::ScrollArea::vertical()
                    .id_salt("history_commits")
                    .auto_shrink([false, false])
                    .show(&mut left[0], |ui| self.history_commits(ui, &mut act));
                egui::ScrollArea::both()
                    .id_salt("history_detail")
                    .auto_shrink([false, false])
                    .show(&mut right[0], |ui| self.history_detail(ui, &mut act));
            });
        }
        if let Some(act) = act {
            self.apply_history(act);
        }
    }

    fn history_top(&mut self, ui: &mut egui::Ui, act: &mut Option<Act>) {
        let h = &mut self.history;
        let current = text(&h.branches["current"]).to_string();
        let open: Vec<&str> = list(&h.branches["uncommitted"])
            .iter()
            .map(|u| text(&u["table"]))
            .collect();
        ui.horizontal_wrapped(|ui| {
            ui.label(tl!("Branch"));
            egui::ComboBox::from_id_salt("history_branch")
                .selected_text(&current)
                .show_ui(ui, |ui| {
                    for b in list(&h.branches["branches"]) {
                        let name = text(&b["name"]);
                        if ui.selectable_label(name == current, name).clicked() && name != current {
                            *act = Some(Act::Switch(name.to_string()));
                        }
                    }
                });
            if ui.button(tl!("Refresh")).clicked() {
                *act = Some(Act::Reload);
            }
            ui.separator();
            if open.is_empty() {
                ui.label(tl!("Everything is committed."));
            } else {
                ui.colored_label(
                    self.skin.palette().accent_warn,
                    tlf!("Not committed yet: {tables}", "tables" => open.join(", ")),
                );
                if ui.button(tl!("Show changes")).clicked() {
                    *act = Some(Act::Compare {
                        from: "HEAD".into(),
                        to: WORKING.into(),
                        title: tl!("Changes not committed yet"),
                    });
                }
            }
        });
        if !open.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut h.message)
                        .hint_text(tl!("What was changed, and why"))
                        .desired_width(320.0),
                );
                let ready = !h.message.trim().is_empty();
                if h.confirm_commit {
                    ui.label(tlf!(
                        "Commit all changes in {tables} to branch {branch}?",
                        "tables" => open.join(", "),
                        "branch" => current
                    ));
                    if ui
                        .add_enabled(ready, egui::Button::new(tl!("Yes, commit")))
                        .clicked()
                    {
                        *act = Some(Act::Commit);
                    }
                    if ui.button(tl!("Cancel")).clicked() {
                        *act = Some(Act::CancelCommit);
                    }
                } else if ui
                    .add_enabled(ready, egui::Button::new(tl!("Commit...")))
                    .clicked()
                {
                    *act = Some(Act::AskCommit);
                }
            });
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(tl!("Compare"));
            for (field, hint) in [(&mut h.from, "HEAD~1"), (&mut h.to, "HEAD")] {
                ui.add(
                    egui::TextEdit::singleline(field)
                        .hint_text(hint)
                        .desired_width(110.0),
                );
            }
            if ui
                .button(tl!("Compare versions"))
                .on_hover_text(tl!(
                    "Commits, branches or tags; HEAD~1 is the one before the newest"
                ))
                .clicked()
            {
                let or = |s: &str, default: &str| match s.trim() {
                    "" => default.to_string(),
                    s => s.to_string(),
                };
                let (from, to) = (or(&h.from, "HEAD~1"), or(&h.to, "HEAD"));
                *act = Some(Act::Compare {
                    title: format!("{from} \u{2192} {to}"),
                    from,
                    to,
                });
            }
            ui.separator();
            ui.label(tl!("Table as it was"));
            let chosen = h
                .as_of_table
                .clone()
                .unwrap_or_else(|| tl!("Choose a table"));
            egui::ComboBox::from_id_salt("history_as_of")
                .selected_text(chosen)
                .show_ui(ui, |ui| {
                    for t in &self.tables {
                        ui.selectable_value(&mut h.as_of_table, Some(t.clone()), t);
                    }
                });
            ui.add(
                egui::TextEdit::singleline(&mut h.as_of_at)
                    .hint_text(tl!("YYYY-MM-DD or commit"))
                    .desired_width(150.0),
            );
            let ready = h.as_of_table.is_some() && !h.as_of_at.trim().is_empty();
            if ui
                .add_enabled(ready, egui::Button::new(tl!("Show table")))
                .clicked()
            {
                *act = Some(Act::ShowAsOf);
            }
        });
    }

    fn history_commits(&self, ui: &mut egui::Ui, act: &mut Option<Act>) {
        for c in list(&self.history.log["commits"]) {
            let title = text(&c["message"]).lines().next().unwrap_or("").to_string();
            let parent = c["parents"].get(0).map(text);
            let clicked = ui
                .add_enabled(parent.is_some(), egui::Link::new(&title))
                .on_hover_text(tl!("Show what this commit changed"))
                .clicked();
            ui.horizontal_wrapped(|ui| {
                ui.weak(format!(
                    "{}  {}  {}",
                    text(&c["author"]),
                    minute(&c["date"]),
                    short_hash(&c["hash"])
                ));
                if !text(&c["refs"]).is_empty() {
                    ui.colored_label(self.skin.palette().accent_ok, text(&c["refs"]));
                }
            });
            ui.add_space(4.0);
            if let (true, Some(parent)) = (clicked, parent) {
                *act = Some(Act::Compare {
                    from: parent.to_string(),
                    to: text(&c["hash"]).to_string(),
                    title: format!("{title} ({})", text(&c["author"])),
                });
            }
        }
        if self.history.log["has_more"] == true {
            ui.weak(tl!("Older commits are not shown."));
        }
    }

    fn history_detail(&self, ui: &mut egui::Ui, act: &mut Option<Act>) {
        match &self.history.detail {
            Detail::None => {
                ui.label(tl!("Click a commit to see what it changed."));
            }
            Detail::Diff {
                title,
                tables,
                rows,
            } => {
                ui.strong(title);
                if list(&tables["tables"]).is_empty() {
                    ui.label(tl!("No differences."));
                }
                let palette = self.skin.palette();
                for t in list(&tables["tables"]) {
                    let name = text(&t["table"]);
                    let (color, word) = change_label(&t["change"], &palette);
                    ui.horizontal(|ui| {
                        if ui.button(name).clicked() {
                            *act = Some(Act::OpenTable(name.to_string()));
                        }
                        if t["change"] != "modified" {
                            ui.colored_label(color, word);
                        }
                        for (kind, n) in [
                            ("added", "rows_added"),
                            ("removed", "rows_deleted"),
                            ("modified", "rows_modified"),
                        ] {
                            if t[n] != 0 {
                                let (color, word) = change_label(&kind.into(), &palette);
                                ui.colored_label(color, format!("{} {word}", t[n]));
                            }
                        }
                        if t["schema_change"] == true {
                            ui.colored_label(palette.accent_warn, tl!("columns changed"));
                        }
                    });
                }
                if let Some(rows) = rows {
                    ui.separator();
                    self.history_rows(ui, rows, act);
                }
            }
            Detail::Row(row) => row_detail(ui, row, &self.skin.palette()),
            Detail::AsOf(res) => as_of_detail(ui, res),
        }
    }

    fn history_rows(&self, ui: &mut egui::Ui, rows: &Value, act: &mut Option<Act>) {
        let table = text(&rows["table"]);
        ui.strong(table);
        for r in list(&rows["rows"]) {
            let (color, word) = change_label(&r["change"], &self.skin.palette());
            ui.horizontal(|ui| {
                ui.colored_label(color, word);
                ui.strong(key_text(&r["key"]));
                if let Some(key) = r["key"].as_object().filter(|k| !k.is_empty()) {
                    if ui.small_button(tl!("Who changed this row?")).clicked() {
                        *act = Some(Act::OpenRow {
                            table: table.to_string(),
                            key: key.clone(),
                        });
                    }
                }
            });
            cells_ui(ui, r);
        }
        if rows["has_more"] == true {
            ui.weak(tl!("Only the first rows are shown."));
        }
    }

    fn apply_history(&mut self, act: Act) {
        match act {
            Act::Reload => self.history.loaded = false,
            Act::AskCommit => self.history.confirm_commit = true,
            Act::CancelCommit => self.history.confirm_commit = false,
            Act::Switch(branch) => match history::switch_branch(&self.store, &branch) {
                Ok(()) => {
                    self.history = HistoryState::default();
                    self.selected_table = None;
                    self.table_rows = None;
                    self.query_result = None;
                    self.refresh_tables();
                    self.status_message = tlf!("Now on branch {branch}", "branch" => branch);
                }
                Err(e) => self.history.error = Some(said(&e.to_string())),
            },
            Act::Commit => match history::commit(&self.store, &self.history.message) {
                Ok(hash) => {
                    self.history = HistoryState::default();
                    self.status_message = tlf!("Committed as {hash}", "hash" => hash);
                }
                Err(e) => {
                    self.history.confirm_commit = false;
                    self.history.error = Some(said(&e.to_string()));
                }
            },
            Act::Compare { from, to, title } => {
                let query = HistoryQuery::Diff {
                    from: Some(from),
                    to: Some(to),
                    table: None,
                    limit: None,
                    offset: None,
                };
                if let Some(tables) = self.ask_history(query) {
                    self.history.detail = Detail::Diff {
                        title,
                        tables,
                        rows: None,
                    };
                }
            }
            Act::OpenTable(table) => {
                let Detail::Diff { tables, .. } = &self.history.detail else {
                    return;
                };
                let query = HistoryQuery::Diff {
                    from: tables["from"].as_str().map(str::to_string),
                    to: tables["to"].as_str().map(str::to_string),
                    table: Some(table),
                    limit: None,
                    offset: None,
                };
                let found = self.ask_history(query);
                if let Detail::Diff { rows, .. } = &mut self.history.detail {
                    *rows = found;
                }
            }
            Act::OpenRow { table, key } => {
                if let Some(row) = self.ask_history(HistoryQuery::Row { table, key }) {
                    self.history.detail = Detail::Row(row);
                }
            }
            Act::ShowAsOf => {
                let query = HistoryQuery::AsOf {
                    table: self.history.as_of_table.clone().unwrap_or_default(),
                    at: self.history.as_of_at.clone(),
                    limit: None,
                    offset: None,
                };
                if let Some(res) = self.ask_history(query) {
                    self.history.detail = Detail::AsOf(res);
                }
            }
        }
    }
}

fn row_detail(ui: &mut egui::Ui, row: &Value, palette: &skins::SkinPalette) {
    ui.strong(format!(
        "{}: {}",
        text(&row["table"]),
        key_text(&row["key"])
    ));
    if row["exists"] == true {
        egui::Grid::new("history_cells")
            .striped(true)
            .num_columns(3)
            .show(ui, |ui| {
                ui.strong(tl!("Column"));
                ui.strong(tl!("Value"));
                ui.strong(tl!("Last changed by"));
                ui.end_row();
                for c in list(&row["cells"]) {
                    ui.label(text(&c["column"]));
                    ui.label(cell(&c["value"]));
                    ui.label(commit_text(&c["commit"]));
                    ui.end_row();
                }
            });
    } else {
        ui.colored_label(palette.accent_b, tl!("This row no longer exists."));
    }
    ui.add_space(8.0);
    ui.strong(tl!("All changes, newest first"));
    for h in list(&row["history"]) {
        let (color, word) = change_label(&h["change"], palette);
        ui.horizontal(|ui| {
            ui.colored_label(color, word);
            ui.label(commit_text(&h["commit"]));
        });
        cells_ui(ui, h);
    }
}

fn as_of_detail(ui: &mut egui::Ui, res: &Value) {
    ui.strong(format!("{} @ {}", text(&res["table"]), text(&res["at"])));
    egui::Grid::new("history_as_of_grid")
        .striped(true)
        .show(ui, |ui| {
            for c in list(&res["columns"]) {
                ui.strong(text(c));
            }
            ui.end_row();
            for r in list(&res["rows"]) {
                for v in list(r) {
                    ui.label(cell(v));
                }
                ui.end_row();
            }
        });
    if res["has_more"] == true {
        ui.weak(tl!("Only the first rows are shown."));
    }
}
