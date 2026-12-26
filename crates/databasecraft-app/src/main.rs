//! L3 DatabaseCraft desktop window on the shared craft shell.
//!
//! The frame (menu bar, sidebar / button bar, status bar, skins, Help Center,
//! command palette, shortcuts, language menu) is craft-biz-ui's
//! `Shell<SuiteApp>`, the same one every suite app uses; `suite.rs` plugs
//! DatabaseCraft's views and actions into it. Views call
//! `databasecraft_core::dispatch` in-process, the same path as CLI and MCP.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::unimplemented)]
#![deny(clippy::todo)]

/// `tl!("Text")`: the catalog row for this English key in the frame's locale.
macro_rules! tl {
    ($key:literal) => {
        databasecraft_core::i18n::t(databasecraft_core::i18n::active(), $key)
    };
}

/// `tlf!("Opened {path}", "path" => value)`: a catalog row with placeholders.
macro_rules! tlf {
    ($key:literal, $($name:literal => $value:expr),* $(,)?) => {
        databasecraft_core::i18n::fmt(
            &databasecraft_core::i18n::t(databasecraft_core::i18n::active(), $key),
            &[$(($name, &$value.to_string())),*],
        )
    };
}

/// `tln!("{n} table", "{n} tables", n)`: the locale's CLDR plural form.
macro_rules! tln {
    ($one:literal, $other:literal, $n:expr) => {
        databasecraft_core::i18n::trn(databasecraft_core::i18n::active(), $one, $other, $n as i64)
    };
}

mod chat_dock;
mod connections;
mod control;
mod dashboard;
mod gui;
mod recent;
mod suite;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_access;
#[cfg(test)]
mod tests_connections;
#[cfg(test)]
mod tests_doctor;
#[cfg(test)]
mod tests_export;
#[cfg(test)]
mod tests_history;
#[cfg(test)]
mod tests_safety;
#[cfg(test)]
mod tests_schema;
#[cfg(test)]
mod tests_search;

use craft_biz_ui::app::{Args as ShellArgs, Shell};
#[cfg(test)]
use databasecraft_core::CONTROL_PORT;
use databasecraft_core::{dispatch, Command};
use databasecraft_store::DatabaseStore;
use eframe::egui;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use tokio::runtime::Runtime;

pub struct AppState {
    pub store: DatabaseStore,
}

impl AppState {
    pub fn new_in_memory() -> Result<Self, databasecraft_store::StoreError> {
        let store = DatabaseStore::open_in_memory()?;
        Ok(Self { store })
    }

    pub fn new_with_file(path: &std::path::Path) -> Result<Self, databasecraft_store::StoreError> {
        let store = DatabaseStore::open(path)?;
        Ok(Self { store })
    }

    pub async fn execute_command(&self, cmd: Command) -> serde_json::Value {
        dispatch(cmd, &self.store).await
    }
}

const USAGE: &str = "DatabaseCraft window

  -f, --file PATH    open this .dbcraft / .sqlite file (default: an in-memory database)
  --control PORT     let local programs work on the open database through this port
                     (usual: 14113; default: closed). They need the token that the window
                     writes to the settings folder; databasecraft-cli mcp --attach reads it";

/// File to open, control port to listen on (none: closed), options for the shared shell.
type OwnArgs = (Option<PathBuf>, Option<u16>, Vec<String>);

/// Split DatabaseCraft's own options off; the rest go to the shared shell.
fn split_args(raw: Vec<String>) -> Result<OwnArgs, String> {
    let mut file = None;
    let mut control = None;
    let mut rest = Vec::new();
    let mut it = raw.into_iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "-f" | "--file" | "--db" => {
                file = Some(PathBuf::from(
                    it.next().ok_or_else(|| format!("{arg} needs a path"))?,
                ));
            }
            "--control" => {
                let port = it.next().and_then(|v| v.parse().ok());
                control = Some(port.ok_or("--control takes a port number")?);
            }
            _ => rest.push(arg),
        }
    }
    Ok((file, control, rest))
}

/// Per-user window settings (layout, skin, zoom, recent files).
fn settings_path() -> Option<PathBuf> {
    recent::config_file().map(|f| f.with_file_name("ui.json"))
}

/// The window around the shell: keeps the shell's own chrome (File, Edit,
/// View...) in German when the app speaks German, English otherwise. The
/// shell ships those two; the app's own text follows all seven locales.
struct Window {
    shell: Shell<gui::DatabaseCraftGui>,
}

impl eframe::App for Window {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let lang = self.shell.app.loc();
        databasecraft_core::i18n::set_active(lang);
        // The shell's own menus (File, Edit, View, Window, Help) follow too.
        self.shell.set_lang(lang.code());
        self.shell.show(ui);
    }
}

fn main() -> ExitCode {
    let (file, control, rest) = match split_args(std::env::args().skip(1).collect()) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}\n\n{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    let args = match ShellArgs::parse_from(rest) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}\n\n{USAGE}");
            return if e == craft_biz_ui::app::HELP {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            };
        }
    };
    databasecraft_core::i18n::init();

    let rt = match Runtime::new() {
        Ok(r) => Arc::new(r),
        Err(e) => {
            eprintln!("[databasecraft] Failed to create tokio runtime: {e}");
            return ExitCode::FAILURE;
        }
    };
    let opened = match file.as_deref() {
        Some(p) => DatabaseStore::open(p),
        None => DatabaseStore::open_in_memory(),
    };
    let store = match opened {
        Ok(s) => Arc::new(s),
        Err(e) => {
            eprintln!("[databasecraft] Could not open the database: {e}");
            return ExitCode::FAILURE;
        }
    };
    let shared: gui::SharedStore = Arc::new(std::sync::RwLock::new(store.clone()));
    let label = file
        .as_ref()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "in-memory database".to_string());
    let mut app = gui::DatabaseCraftGui::new(store, rt.clone())
        .with_shared_store(shared.clone())
        .with_persisted_recents()
        .with_persisted_connections()
        .with_db_label(label);
    if let Some(p) = file.as_ref() {
        let full = std::fs::canonicalize(p).unwrap_or_else(|_| p.clone());
        app.current_target = Some(connections::Target::Sqlite {
            path: gui::display_path(&full),
        });
    }
    if args.demo {
        app.seed_preset("northwind");
    }

    // File > Open and Open Recent rebuild the app on the chosen database; the
    // runtime and the control port's handle carry over. `:memory:` is SQLite's
    // own name for an in-memory database.
    let (open_rt, open_shared) = (rt.clone(), shared.clone());
    let opener = move |path: &std::path::Path| -> Result<gui::DatabaseCraftGui, String> {
        let fresh = DatabaseStore::open_in_memory().map_err(|e| e.to_string())?;
        let mut next = gui::DatabaseCraftGui::new(Arc::new(fresh), open_rt.clone())
            .with_shared_store(open_shared.clone())
            .with_persisted_recents()
            .with_persisted_connections();
        if path.as_os_str() == ":memory:" {
            next.new_in_memory_database()?;
        } else {
            next.open_database_file(path)?;
        }
        Ok(next)
    };
    let current = file.unwrap_or_else(|| PathBuf::from(":memory:"));
    let mut shell = Shell::new(app, settings_path())
        .with_args(&args)
        .with_opener(current, opener);

    if args.smoke {
        databasecraft_core::i18n::set_active(shell.app.loc());
        return match shell.smoke() {
            Ok(v) => {
                println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("smoke: {e}");
                ExitCode::FAILURE
            }
        };
    }

    if let Some(port) = control {
        control::spawn(&rt, shared, port);
    }
    run(Window { shell }, args.size)
}

/// Open the window (blocks until it closes). Mirrors `Shell::run`, with the
/// [`Window`] wrapper in between.
fn run(window: Window, size: Option<(f32, f32)>) -> ExitCode {
    use craft_biz_ui::app::SuiteApp;
    let title = window.shell.app.name().to_string();
    let (w, h) = size.unwrap_or((1440.0, 900.0));
    let viewport = egui::ViewportBuilder::default()
        .with_inner_size([w, h])
        .with_min_inner_size([980.0, 620.0])
        .with_title(title.clone())
        .with_app_id(window.shell.app.id());
    let options = eframe::NativeOptions {
        viewport,
        wgpu_options: craft_biz_ui::renderer::wgpu_options(
            craft_biz_ui::renderer::RenderMode::from_env(),
        ),
        ..Default::default()
    };
    match eframe::run_native(&title, options, Box::new(move |_cc| Ok(Box::new(window)))) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("[databasecraft] window error: {e}");
            ExitCode::FAILURE
        }
    }
}
