//! One skin for the whole window: page, menu bar, sidebar and status bar.

use super::*;
use craft_biz_ui::skins::SkinId;
use craft_biz_ui::theme;

type Res = Result<(), Box<dyn std::error::Error>>;

fn app() -> Result<gui::DatabaseCraftGui, Box<dyn std::error::Error>> {
    let store = Arc::new(DatabaseStore::open_in_memory()?);
    let rt = Arc::new(tokio::runtime::Runtime::new()?);
    let mut app = gui::DatabaseCraftGui::new(store, rt);
    // Nothing here may write the user's own files.
    app.skin = craft_biz_ui::skins::SkinState {
        app: String::new(),
        ..Default::default()
    };
    app.persist_recents = false;
    Ok(app)
}

fn window(app: gui::DatabaseCraftGui) -> Window {
    Window {
        dark: !app.skin.skin.is_light(),
        shell: Some(Shell::new(app, None).with_args(&ShellArgs {
            dark: Some(true),
            ..ShellArgs::default()
        })),
    }
}

fn frame(w: &mut Window, ctx: &egui::Context) -> egui::FullOutput {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1400.0, 900.0),
        )),
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |ui| w.show(ui));
    out.textures_delta.clear();
    out
}

#[test]
fn every_skin_reaches_the_bars_of_the_window() -> Res {
    let ctx = egui::Context::default();
    let mut w = window(app()?);
    for skin in SkinId::ALL {
        if let Some(s) = &mut w.shell {
            s.app.skin.select(skin);
        }
        // The second frame has the shell's light or dark setting in step.
        frame(&mut w, &ctx);
        frame(&mut w, &ctx);
        let s = w.shell.as_ref().ok_or("window lost its shell")?;
        assert_eq!(s.app.skin.skin, skin, "the shell changed the skin back");
        assert_eq!(w.dark, !skin.is_light());
        assert_eq!(s.app.last_shell_dark, Some(!skin.is_light()), "{skin:?}");
        let want = s.app.skin.palette().tokens();
        assert_eq!(
            format!("{:?}", theme::current(&ctx)),
            format!("{want:?}"),
            "{skin:?}"
        );
    }
    Ok(())
}

#[test]
fn the_light_dark_switch_of_the_status_bar_changes_the_skin() -> Res {
    let mut app = app()?;
    app.skin.select(SkinId::CockpitDark);
    app.follow_shell_dark(true);
    assert_eq!(app.skin.skin, SkinId::CockpitDark);
    app.follow_shell_dark(false);
    assert!(app.skin.skin.is_light());
    app.follow_shell_dark(true);
    assert_eq!(app.skin.skin, SkinId::CockpitDark);
    Ok(())
}

#[test]
fn a_frozen_backdrop_asks_for_no_new_frames() -> Res {
    let delay = |animate: bool| -> Result<std::time::Duration, Box<dyn std::error::Error>> {
        let ctx = egui::Context::default();
        let mut a = app()?;
        a.skin.backdrop = craft_biz_ui::skins::BackdropStyle::StarfieldWarp;
        a.skin.animate_backdrop = animate;
        let mut out = egui::FullOutput::default();
        for _ in 0..4 {
            out = ctx.run_ui(egui::RawInput::default(), |ui| a.paint_page_backdrop(ui));
            out.textures_delta.clear();
        }
        out.viewport_output
            .values()
            .map(|v| v.repaint_delay)
            .min()
            .ok_or_else(|| "no viewport".into())
    };
    assert!(delay(true)? <= std::time::Duration::from_millis(120));
    assert!(delay(true)? > std::time::Duration::from_millis(30));
    assert!(delay(false)? > std::time::Duration::from_secs(60));
    Ok(())
}

#[test]
fn command_line_looks_are_not_saved() -> Res {
    let mut a = app()?;
    a.skin.app = "databasecraft-test-never-written".into();
    let mut args = ShellArgs {
        skin: Some("DaylightStudio".into()),
        lang: Some("ja".into()),
        ..ShellArgs::default()
    };
    apply_look_args(&mut a, &mut args);
    assert_eq!(a.skin.skin, SkinId::DaylightStudio);
    assert_eq!((args.dark, args.skin, args.lang), (Some(false), None, None));
    assert_eq!(a.locale, "ja");
    let dir = std::env::var("LOCALAPPDATA").unwrap_or_default();
    assert!(!std::path::Path::new(&dir).join(&a.skin.app).exists());

    let mut args = ShellArgs {
        dark: Some(true),
        ..ShellArgs::default()
    };
    apply_look_args(&mut a, &mut args);
    assert!(!a.skin.skin.is_light(), "--dark leaves the light skin");
    Ok(())
}
