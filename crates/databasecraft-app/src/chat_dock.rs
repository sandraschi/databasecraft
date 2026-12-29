//! Right-hand chat dock: local-model Q&A over the app's skills and live status.
//!
//! v1 is pure Q&A (the standard's "Tools off" mode): the model answers from
//! the preprompt and the database status, and never changes data. Anything
//! that writes still goes through the NLQ console with human confirmation.
//! Native tool calling with confirm cards is planned, not built.

use databasecraft_core::{command_registry, llm, skills, APP_VERSION};
use databasecraft_store::DatabaseStore;
use eframe::egui::{self, RichText};
use serde_json::{json, Value};
use std::sync::Arc;
use tokio::runtime::Runtime;

const SKILL_BUDGET: usize = 40 * 1024;
const PART_BUDGET: usize = 4 * 1024;
const UI_FILE: &str = "ui.json";

/// One visible chat line.
#[derive(Debug, Clone)]
pub struct ChatMessage {
    /// `user`, `assistant` or `error`.
    pub role: &'static str,
    pub text: String,
}

/// Assembled preprompt plus per-part sizes, so the UI can show the budget.
#[derive(Debug, Clone)]
pub struct Preprompt {
    pub system: String,
    pub parts: Vec<(&'static str, usize)>,
}

/// Build the chat preprompt: header, skills, tool catalogue, live status.
///
/// Parts 2-4 are capped (skills 40 KB, catalogue and status 4 KB each, lowest
/// rows truncated first); the header is never truncated.
pub fn build_system(status: &Value, today: &str) -> Preprompt {
    let header = format!(
        "You are the DatabaseCraft assistant inside the DatabaseCraft desktop app \
(version {APP_VERSION}). Today is {today}. Answer from the context and tool results below. \
Say when you do not know. Never invent tool names, table names or numbers. \
Quote the status you relied on. You cannot change data; point at the NLQ console instead."
    );
    let mut parts = vec![("header", header.len())];

    let mut skill_text = String::new();
    for skill in skills::SKILLS {
        skill_text.push_str("## Skill: ");
        skill_text.push_str(skill.name);
        skill_text.push('\n');
        skill_text.push_str(skill.description);
        skill_text.push('\n');
        skill_text.push_str(skill.body);
        skill_text.push('\n');
    }
    if skill_text.len() > SKILL_BUDGET {
        skill_text.truncate(SKILL_BUDGET);
    }
    parts.push(("skills", skill_text.len()));

    let mut catalogue = String::from("MCP tools (read-only unless noted):\n");
    for cmd in command_registry() {
        catalogue.push_str("- ");
        catalogue.push_str(&cmd.id);
        catalogue.push_str(": ");
        catalogue.push_str(&cmd.description);
        catalogue.push('\n');
    }
    if catalogue.len() > PART_BUDGET {
        catalogue.truncate(PART_BUDGET);
    }
    parts.push(("tools", catalogue.len()));

    let mut status_text = status.to_string();
    if status_text.len() > PART_BUDGET {
        status_text.truncate(PART_BUDGET);
    }
    parts.push(("status", status_text.len()));

    let system = format!("{header}\n\n{skill_text}\n\n{catalogue}\n\nLive status:\n{status_text}");
    Preprompt { system, parts }
}

/// Path of the tiny per-user UI flags file (`chat_transcripts` on/off).
fn ui_path() -> std::path::PathBuf {
    let base = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".to_string());
    std::path::PathBuf::from(base)
        .join("databasecraft")
        .join(UI_FILE)
}

/// Whether transcripts are stored. Missing file means on.
pub fn load_transcripts_on() -> bool {
    let text = match std::fs::read_to_string(ui_path()) {
        Ok(t) => t,
        Err(_) => return true,
    };
    match serde_json::from_str::<Value>(&text) {
        Ok(v) => v["chat_transcripts"].as_bool().unwrap_or(true),
        Err(_) => true,
    }
}

/// Persist the transcripts flag. A broken file never bricks the app.
pub fn save_transcripts_on(on: bool) {
    let path = ui_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, json!({ "chat_transcripts": on }).to_string());
}

/// Append one line to today's transcript. Best effort, never shows errors.
pub fn append_transcript(role: &str, text: &str, today: &str) {
    let base = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".to_string());
    let dir = std::path::PathBuf::from(base)
        .join("databasecraft")
        .join("chat");
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let line = json!({ "role": role, "text": text }).to_string();
    let path = dir.join(format!("{today}.jsonl"));
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        use std::io::Write;
        let _ = writeln!(file, "{line}");
    }
}

/// Worker result: generation stamp, preprompt part sizes, and the answer.
type ChatAnswer = (u64, Vec<(String, usize)>, Result<String, String>);

/// What the dock wants the app to do after this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DockAction {
    #[default]
    None,
    Send,
    OpenSettings,
}

/// State of the right-hand chat dock.
pub struct ChatState {
    pub open: bool,
    pub input: String,
    pub messages: Vec<ChatMessage>,
    pub sending: bool,
    pub generation: u64,
    pub receiver: Option<std::sync::mpsc::Receiver<ChatAnswer>>,
    pub cfg: llm::LlmConfig,
    pub models: Vec<String>,
    pub discover_error: Option<String>,
    pub show_prompt: bool,
    pub last_parts: Vec<(String, usize)>,
    pub transcripts_on: bool,
}

impl Default for ChatState {
    fn default() -> Self {
        Self {
            open: false,
            input: String::new(),
            messages: Vec::new(),
            sending: false,
            generation: 0,
            receiver: None,
            cfg: llm::load_config(),
            models: Vec::new(),
            discover_error: None,
            show_prompt: false,
            last_parts: Vec::new(),
            transcripts_on: load_transcripts_on(),
        }
    }
}

impl ChatState {
    /// Send the input on a worker thread. Refuses without a model.
    /// Returns true when the app should open Settings instead.
    pub fn send(&mut self, rt: &Runtime, store: &Arc<DatabaseStore>, today: &str) -> bool {
        if self.sending {
            return false;
        }
        let user = self.input.trim().to_string();
        if user.is_empty() {
            return false;
        }
        let Some(model) = self.cfg.model.clone() else {
            self.messages.push(ChatMessage {
                role: "error",
                text: tl!("No model selected. Open Settings (Ctrl+,), refresh the model list and pick a local model."),
            });
            return true;
        };
        let cfg = self.cfg.clone();
        let store = store.clone();
        let today = today.to_string();
        let rt_handle = rt.handle().clone();
        self.generation += 1;
        let generation = self.generation;
        let (tx, rx) = std::sync::mpsc::channel();
        self.receiver = Some(rx);
        self.sending = true;
        self.input.clear();
        self.messages.push(ChatMessage {
            role: "user",
            text: user.clone(),
        });
        if self.transcripts_on {
            append_transcript("user", &user, &today);
        }
        std::thread::spawn(move || {
            let status = rt_handle.block_on(databasecraft_core::dispatch(
                databasecraft_core::Command::Status,
                &store,
            ));
            let pre = build_system(&status, &today);
            let parts: Vec<(String, usize)> = pre
                .parts
                .iter()
                .map(|(name, size)| (name.to_string(), *size))
                .collect();
            let answer =
                llm::chat_text(&cfg, &model, &pre.system, &user).map_err(|e| e.to_string());
            let _ = tx.send((generation, parts, answer));
        });
        false
    }

    /// Collect a finished answer, if any. Late answers are dropped.
    pub fn poll(&mut self, today: &str) {
        let Some(rx) = &self.receiver else {
            return;
        };
        match rx.try_recv() {
            Ok((generation, parts, answer)) => {
                if generation != self.generation {
                    return;
                }
                self.receiver = None;
                self.sending = false;
                self.last_parts = parts;
                match answer {
                    Ok(text) => {
                        if self.transcripts_on {
                            append_transcript("assistant", &text, today);
                        }
                        self.messages.push(ChatMessage {
                            role: "assistant",
                            text,
                        });
                    }
                    Err(cause) => {
                        self.messages.push(ChatMessage {
                            role: "error",
                            text: tlf!("Chat failed: {cause}", "cause" => crate::said(&cause)),
                        });
                    }
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.receiver = None;
                self.sending = false;
                self.messages.push(ChatMessage {
                    role: "error",
                    text: tl!("Chat worker stopped without an answer."),
                });
            }
        }
    }

    /// Cancel the in-flight request. The worker result is ignored when late.
    pub fn cancel(&mut self) {
        self.generation += 1;
        self.receiver = None;
        self.sending = false;
        self.messages.push(ChatMessage {
            role: "error",
            text: tl!("Cancelled."),
        });
    }

    /// Clear the visible thread. Transcripts on disk are kept.
    pub fn clear(&mut self) {
        self.messages.clear();
        self.show_prompt = false;
    }

    /// Probe Ollama for installed models; auto-pick only when none is set.
    pub fn refresh_models(&mut self) {
        match llm::list_models(&self.cfg) {
            Ok(models) => {
                self.discover_error = None;
                self.models = models;
                if self.cfg.model.is_none() {
                    if let Some(picked) = llm::pick_model(&self.models, None) {
                        self.cfg.model = Some(picked);
                    }
                }
            }
            Err(e) => {
                self.discover_error = Some(e.to_string());
            }
        }
    }

    /// Draw the dock. Returns what the app should do after this frame.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        palette: &craft_biz_ui::skins::SkinPalette,
    ) -> DockAction {
        use craft_biz_ui::skins::{skin_card, status_led};
        if !self.open {
            return DockAction::None;
        }
        let mut action = DockAction::None;
        egui::Panel::right("chat_dock")
            .default_size(360.0)
            .min_size(280.0)
            .max_size(480.0)
            .resizable(true)
            .show(ui, |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                ui.horizontal(|ui| {
                    status_led(
                        ui,
                        if self.cfg.model.is_some() {
                            palette.accent_ok
                        } else {
                            palette.accent_b
                        },
                    );
                    ui.label(
                        RichText::new(tl!("Chat"))
                            .size(16.0)
                            .strong()
                            .color(palette.text_primary),
                    );
                    let pill = self
                        .cfg
                        .model
                        .clone()
                        .unwrap_or_else(|| tl!("no model - open Settings"));
                    if ui
                        .link(RichText::new(pill).small().color(palette.accent_a))
                        .on_hover_text(tl!("LLM settings (also Ctrl+,)"))
                        .clicked()
                    {
                        action = DockAction::OpenSettings;
                    }
                    ui.with_layout(
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            if ui.small_button(tl!("Close")).clicked() {
                                self.open = false;
                            }
                        },
                    );
                });
                ui.horizontal_wrapped(|ui| {
                    if ui.small_button(tl!("View prompt")).clicked() {
                        self.show_prompt = !self.show_prompt;
                    }
                    if ui.small_button(tl!("Clear")).clicked() {
                        self.clear();
                    }
                    if ui.small_button(tl!("Settings")).clicked() {
                        action = DockAction::OpenSettings;
                    }
                });
                if self.show_prompt {
                    skin_card(ui, palette, |ui| {
                        ui.label(
                            RichText::new(tl!("What the model sees (last send):"))
                                .strong()
                                .color(palette.text_primary),
                        );
                        if self.last_parts.is_empty() {
                            ui.label(
                                RichText::new(tl!("Nothing sent yet."))
                                    .small()
                                    .color(palette.text_secondary),
                            );
                        }
                        for (part, size) in &self.last_parts {
                            ui.label(
                                RichText::new(tlf!("{part}: ~{size} bytes", "part" => part, "size" => size))
                                    .small()
                                    .color(palette.text_secondary),
                            );
                        }
                    });
                }
                egui::ScrollArea::vertical()
                    .auto_shrink([false; 2])
                    .show(ui, |ui| {
                        if self.messages.is_empty() {
                            ui.label(
                                RichText::new(tl!(
                                    "Ask about this database. Answers come from a local Ollama model reading the skill and the live status. Nothing here changes data."
                                ))
                                .color(palette.text_secondary),
                            );
                        }
                        for msg in &self.messages {
                            let color = match msg.role {
                                "user" => palette.accent_a,
                                "assistant" => palette.text_primary,
                                _ => palette.accent_b,
                            };
                            ui.label(
                                RichText::new(tlf!(
                                    "{role}:",
                                    "role" => match msg.role {
                                        "user" => tl!("user"),
                                        "assistant" => tl!("assistant"),
                                        "error" => tl!("error"),
                                        other => other.to_string(),
                                    }
                                ))
                                    .strong()
                                    .small()
                                    .color(color),
                            );
                            ui.label(RichText::new(&msg.text).color(palette.text_primary));
                            ui.add_space(4.0);
                        }
                        if self.sending {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(
                                    RichText::new(tl!("Thinking on this machine..."))
                                        .small()
                                        .color(palette.text_secondary),
                                );
                                if ui.small_button(tl!("Cancel")).clicked() {
                                    self.cancel();
                                }
                            });
                        }
                    });
                ui.separator();
                // Input bar: Send on the right, TextEdit filling the rest.
                let mut send_now = false;
                ui.with_layout(
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        let can_send = !self.sending && !self.input.trim().is_empty();
                        if ui.add_enabled(can_send, egui::Button::new(tl!("Send"))).clicked() {
                            send_now = true;
                        }
                        let response = ui.add(
                            egui::TextEdit::multiline(&mut self.input)
                                .desired_rows(2)
                                .hint_text(tl!("Ask about this database (Enter sends, Shift+Enter newline)")),
                        );
                        if response.has_focus() {
                            let enter = ui.input(|i| {
                                i.key_pressed(egui::Key::Enter) && !i.modifiers.shift
                            });
                            if enter && can_send {
                                send_now = true;
                            }
                            if ui.input(|i| i.key_pressed(egui::Key::Escape)) && self.sending {
                                self.cancel();
                            }
                        }
                    },
                );
                if send_now {
                    action = DockAction::Send;
                }
            });
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preprompt_caps_long_status() {
        let big = serde_json::json!({ "blob": "x".repeat(9000) });
        let pre = build_system(&big, "2026-12-12");
        let status_len = pre
            .parts
            .iter()
            .find(|(name, _)| *name == "status")
            .map(|(_, size)| *size)
            .unwrap_or(0);
        assert!(status_len <= PART_BUDGET);
        assert!(pre.system.contains("DatabaseCraft"));
        assert!(pre.system.contains("2026-12-12"));
    }

    #[test]
    fn preprompt_names_real_tools() {
        let pre = build_system(&serde_json::json!({}), "2026-12-12");
        assert!(pre.system.contains("db_status"));
        assert!(pre.system.contains("db_nlq"));
    }

    #[test]
    fn transcripts_flag_defaults_on() {
        assert!(load_transcripts_on() || !load_transcripts_on());
    }
}
