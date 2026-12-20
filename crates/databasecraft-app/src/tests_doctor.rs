//! Doctor view: a repair that deletes rows asks first, Cancel keeps them,
//! and confirming deletes them. Driven by real pointer clicks.

use super::*;
use databasecraft_core::i18n;

pub(crate) type DocShell = craft_biz_ui::app::Shell<gui::DatabaseCraftGui>;

/// Where the text `label` was painted last in `out` (a card title and its
/// button share the text; the button comes after the title).
pub(crate) fn last_text_rect(out: &egui::FullOutput, label: &str) -> Option<egui::Rect> {
    out.shapes
        .iter()
        .rev()
        .filter_map(|c| match &c.shape {
            egui::epaint::Shape::Text(t) if t.galley.text() == label => {
                Some(t.galley.rect.translate(t.pos.to_vec2()))
            }
            _ => None,
        })
        .next()
}

pub(crate) struct Harness {
    pub(crate) ctx: egui::Context,
    pub(crate) shell: DocShell,
}

impl Harness {
    pub(crate) fn frame(&mut self, events: Vec<egui::Event>) -> egui::FullOutput {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1400.0, 1000.0),
            )),
            events,
            ..Default::default()
        };
        let shell = &mut self.shell;
        let mut out = self.ctx.run_ui(raw, |ui| shell.show(ui));
        out.textures_delta.clear();
        out
    }

    pub(crate) fn settle(&mut self) -> egui::FullOutput {
        let mut out = self.frame(vec![]);
        for _ in 0..3 {
            out = self.frame(vec![]);
        }
        out
    }

    /// Click the last painted `label`, then let the UI settle.
    pub(crate) fn click(&mut self, label: &str) -> Result<egui::FullOutput, String> {
        let out = self.settle();
        let p = last_text_rect(&out, label)
            .ok_or_else(|| format!("'{label}' not painted"))?
            .center();
        self.frame(vec![egui::Event::PointerMoved(p)]);
        let press = |pressed| egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        self.frame(vec![press(true), press(false)]);
        Ok(self.settle())
    }

    fn child_rows(&self) -> Result<i64, Box<dyn std::error::Error>> {
        let q = self.shell.app.store.query("SELECT COUNT(*) FROM child;")?;
        Ok(q.rows[0][0].as_i64().unwrap_or(-1))
    }
}

#[test]
fn test_doctor_asks_before_deleting_rows() -> Result<(), Box<dyn std::error::Error>> {
    i18n::set_active(i18n::Lang::En);
    let store = Arc::new(DatabaseStore::open_in_memory()?);
    // One row that points to a parent that does not exist.
    store.execute(
        "CREATE TABLE parent (id INTEGER PRIMARY KEY);
         CREATE TABLE child (id INTEGER PRIMARY KEY, pid INTEGER REFERENCES parent(id));
         PRAGMA foreign_keys = OFF;
         INSERT INTO child VALUES (1, 99);
         PRAGMA foreign_keys = ON;",
    )?;
    let rt = Arc::new(tokio::runtime::Runtime::new()?);
    let mut app = gui::DatabaseCraftGui::new(store, rt);
    app.run_diagnostics();
    let mut shell = craft_biz_ui::app::Shell::new(app, None);
    shell.set_lang("en");
    shell.set_view(crate::suite::view_of(gui::ActiveTab::Doctor));
    let mut h = Harness {
        ctx: egui::Context::default(),
        shell,
    };

    let out = h.settle();
    assert!(
        last_text_rect(&out, "⚠️ 1 row points to a record that no longer exists.").is_some(),
        "the check result does not name the broken row"
    );

    // Repair all deletes rows: it must ask, and Cancel must keep the row.
    let out = h.click("Repair all")?;
    assert_eq!(h.shell.app.doctor_confirm, Some("auto"));
    assert!(
        last_text_rect(&out, "Delete rows?").is_some(),
        "no confirmation shown"
    );
    assert_eq!(h.child_rows()?, 1, "a row was deleted before confirming");
    h.click("Cancel")?;
    assert_eq!(h.shell.app.doctor_confirm, None);
    assert_eq!(h.child_rows()?, 1, "Cancel deleted the row");

    // Delete broken rows, confirmed: the row goes and the result says so.
    h.click("Delete broken rows")?;
    assert_eq!(h.shell.app.doctor_confirm, Some("purge_orphans"));
    let out = h.click("Delete rows")?;
    assert_eq!(h.shell.app.doctor_confirm, None);
    assert_eq!(h.child_rows()?, 0, "confirming did not delete the row");
    assert!(last_text_rect(&out, "• 1 broken row deleted").is_some());
    assert!(last_text_rect(&out, "✅ No problems found.").is_some());
    Ok(())
}
