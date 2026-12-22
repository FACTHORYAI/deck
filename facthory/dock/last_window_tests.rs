//! The window's close and the Dock's click (`last_window.rs`): part of the Facthory patch set
//! (`facthory/dock/`), not of upstream.

use egui::{Context, RawInput, ViewportCommand, ViewportEvent, ViewportId};
use serde_json::json;

use crate::{Services, SlideApp};

/// The app's frames as eframe runs them for its window; the logic alone while it is hidden.
struct Window {
    ctx: Context,
    app: SlideApp,
    /// The window is on screen: the last `Visible` the app sent.
    visible: bool,
    /// The app let its window's close through: on macOS that is the quit.
    ended: bool,
    /// A `Close` the app sent, which reaches it in the next frame.
    close: bool,
    /// The window was told to leave full screen, or a minimized one to come back.
    left_full_screen: bool,
    restored: bool,
}

impl Window {
    /// A window on one presentation, in an app that stays when it closes, as on macOS.
    fn new() -> Window {
        let ctx = Context::default();
        crate::framework::install_headless(&ctx);
        let mut app = SlideApp::new(facthorydeck_engine::Session::new(), Services::default());
        app.keep_running_without_window();
        app.session.execute("file.new", &json!({})).unwrap();
        let mut window = Window { ctx, app, visible: true, ended: false, close: false, left_full_screen: false, restored: false };
        window.frames(2);
        window
    }

    fn frame(&mut self) {
        let mut input = RawInput::default();
        let root = input.viewports.entry(ViewportId::ROOT).or_default();
        if std::mem::take(&mut self.close) {
            root.events.push(ViewportEvent::Close);
        }
        let asked = !root.events.is_empty();
        let Window { ctx, app, visible, .. } = self;
        let ctx = ctx.clone();
        let mut out = ctx.run_ui(input, |ui| {
            app.close_path(ui.ctx());
            // Only the dialogs of the window are drawn: the canvas needs fonts and a renderer.
            if *visible {
                crate::dialogs::show(app, ui.ctx());
            }
        });
        out.textures_delta.clear(); // not painted
        let mut held = false;
        for command in out.viewport_output.get(&ViewportId::ROOT).map(|o| o.commands.clone()).unwrap_or_default() {
            match command {
                ViewportCommand::Visible(on) => self.visible = on,
                ViewportCommand::Close => self.close = true,
                ViewportCommand::CancelClose => held = true,
                ViewportCommand::Fullscreen(false) => self.left_full_screen = true,
                ViewportCommand::Minimized(false) => self.restored = true,
                _ => {}
            }
        }
        // On macOS the framework answers a close that goes through with the platform's quit, which
        // holds the window as well: there, what the app decided is asked of it.
        self.ended |= asked && if cfg!(target_os = "macos") { self.app.close_ends_the_app() && !self.app.asks_to_close() } else { !held };
    }

    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.frame();
        }
    }

    fn press_the_red_button(&mut self) {
        self.close = true;
        self.frames(3);
    }

    /// A click in the Dock, as the app's `logic` passes it on.
    fn click(&mut self) {
        let ctx = self.ctx.clone();
        self.app.show_a_window(&ctx);
        self.frames(2);
    }

    fn quit(&mut self) {
        let ctx = self.ctx.clone();
        self.app.request_quit(&ctx);
        self.frames(3);
    }

    fn change(&mut self) {
        self.app.session.execute("slide.new", &json!({})).unwrap();
        assert!(self.app.session.documents()[0].is_dirty());
    }

    /// Answers the question about unsaved changes, as its buttons do.
    fn answer(&mut self, save: Option<bool>) {
        assert!(self.app.asks_to_close(), "no question is open");
        self.app.dialog = None;
        if save == Some(false) {
            self.app.quit_confirmed = true;
            self.close = true;
        }
        self.frames(3);
    }
}

#[test]
fn the_window_closes_the_app_stays_and_a_dock_click_opens_it_again() {
    let mut w = Window::new();
    for _ in 0..2 {
        w.press_the_red_button();
        assert!(!w.visible && !w.ended, "the window is gone, the app is not");
        assert!(w.app.without_window() && w.app.session.documents().is_empty());

        w.click();
        assert!(w.visible && !w.ended && !w.app.without_window(), "a click in the Dock opens it");
        assert!(w.app.session.active().is_none(), "on the start screen");
        w.click();
        assert!(w.visible && !w.ended, "a click with a window open changes nothing");
    }
}

#[test]
fn the_window_asks_about_unsaved_changes_first() {
    let mut w = Window::new();
    w.change();
    w.press_the_red_button();
    assert!(w.visible && w.app.asks_to_close() && !w.ended);
    w.click();
    assert!(w.app.asks_to_close(), "a click in the Dock leaves the question");

    w.answer(None);
    assert!(w.visible && !w.ended && w.app.session.documents().len() == 1, "Cancel keeps the window");

    w.press_the_red_button();
    w.answer(Some(false));
    assert!(!w.visible && !w.ended && w.app.without_window(), "Don't Save closes the window, not the app");
    w.click();
    assert!(w.visible && w.app.session.documents().is_empty() && !w.app.quit_confirmed);

    // The next presentation is asked about again.
    w.app.session.execute("file.new", &json!({})).unwrap();
    w.change();
    w.press_the_red_button();
    assert!(w.visible && w.app.asks_to_close());
}

#[test]
fn quit_ends_the_app_with_a_window_and_without_one() {
    let mut w = Window::new();
    w.quit();
    assert!(w.ended);

    let mut w = Window::new();
    w.press_the_red_button();
    assert!(!w.ended);
    w.quit();
    assert!(w.ended);
}

#[test]
fn a_cancelled_quit_leaves_the_next_close_to_the_window() {
    let mut w = Window::new();
    w.change();
    w.quit();
    assert!(!w.ended && w.app.asks_to_close());
    w.answer(None);
    assert!(!w.ended && !w.app.quitting());

    w.press_the_red_button();
    w.answer(Some(false));
    assert!(!w.ended && w.app.without_window(), "the red button closes the window alone");

    // And one that is answered goes through.
    w.app.session.execute("file.new", &json!({})).unwrap();
    w.frames(2);
    assert!(w.visible, "a presentation an agent opened brings the window");
    w.change();
    w.quit();
    w.answer(Some(false));
    assert!(w.ended);
}

/// Windows and Linux: the window's close quits, as upstream has it.
#[test]
fn elsewhere_the_window_is_the_app() {
    let mut w = Window::new();
    w.app.last_window = Default::default();
    w.press_the_red_button();
    assert!(w.ended && !w.app.without_window());
}

#[test]
fn a_start_without_a_window_opens_one_on_a_click() {
    let mut w = Window::new();
    w.app.session.close_document(0);
    let ctx = w.ctx.clone();
    w.app.start_without_window(&ctx);
    w.frames(2);
    assert!(!w.visible && w.app.without_window());
    w.click();
    assert!(w.visible);
}

/// What Cmd+Q does (the menu's item, which the dock crate hands to `request_quit`): the question
/// shows, also when the window was minimized, and Cancel keeps the app and the work.
#[test]
fn quit_with_unsaved_work_asks_and_cancel_keeps_the_app_and_the_work() {
    let mut w = Window::new();
    w.change();
    let slides = w.app.session.documents()[0].doc.slides.len();
    w.quit();
    assert!(!w.ended && w.visible && w.app.asks_to_close());
    assert!(w.restored, "a minimized window comes back with it");
    w.answer(None);
    assert!(!w.ended && w.visible && !w.app.quitting());
    let kept = &w.app.session.documents()[0];
    assert!(kept.is_dirty() && kept.doc.slides.len() == slides);
}

/// Hidden in full screen, the window would leave its black space behind.
#[test]
fn a_window_in_full_screen_leaves_it_before_it_is_hidden() {
    for in_a_show in [false, true] {
        let mut w = Window::new();
        w.app.fills_screen(true);
        if in_a_show {
            w.app.start_show(0, false);
        }
        w.press_the_red_button();
        assert!(w.left_full_screen && w.app.show.is_none(), "in a show: {in_a_show}");
        assert!(w.visible && !w.ended && !w.app.without_window(), "it is still on its way out");
        w.app.fills_screen(false);
        w.frames(1);
        assert!(!w.visible && w.app.without_window(), "in a show: {in_a_show}");
        w.click();
        assert!(w.visible);
    }

    // A click in the Dock meanwhile keeps the window.
    let mut w = Window::new();
    w.app.fills_screen(true);
    w.press_the_red_button();
    w.click();
    w.app.fills_screen(false);
    w.frames(3);
    assert!(w.visible && !w.app.without_window());
}

/// The question about unsaved changes ends a slide show as Escape does.
#[test]
fn the_question_ends_a_slide_show_and_its_full_screen() {
    let mut w = Window::new();
    w.change();
    w.app.start_show(0, false);
    w.press_the_red_button();
    assert!(w.app.asks_to_close() && w.app.show.is_none() && w.left_full_screen && w.visible);
}

/// Text on the slide goes into the presentation as it is typed; a side field writes its own as it
/// loses the focus, which a close must not skip. Both ways to close ask about it.
#[test]
fn text_still_being_typed_is_written_and_asked_about() {
    for (field, quit) in [(false, false), (false, true), (true, false), (true, true)] {
        let case = format!("in a side field: {field}, quit: {quit}");
        let ctx = Context::default();
        crate::framework::install_headless(&ctx);
        let mut app = SlideApp::new(facthorydeck_engine::Session::new(), Services::default());
        app.keep_running_without_window();
        app.session.execute("file.new", &json!({})).unwrap();
        let id = app.session.execute("insert.textBox", &json!({"rect": [100.0, 100.0, 300.0, 80.0], "text": "Box"})).unwrap()["id"].clone();
        let mut w = Window { ctx, app, visible: true, ended: false, close: false, left_full_screen: false, restored: false };
        // Saved: from here on only the typed text makes it dirty.
        let file = std::env::temp_dir().join(format!("facthory-typing-{}-{field}-{quit}.pptx", std::process::id()));
        w.app.session.execute("file.saveAs", &json!({"path": file})).unwrap();
        assert!(!w.app.session.documents()[0].is_dirty(), "{case}");
        let alt = egui::Id::unique("a side field");
        let shown = std::cell::RefCell::new(String::new());
        // A frame with the field beside the rest, as the Format pane has it for the alt text.
        let frame = |w: &mut Window, typed: Option<&str>| {
            let mut input = RawInput::default();
            if std::mem::take(&mut w.close) {
                input.viewports.entry(ViewportId::ROOT).or_default().events.push(ViewportEvent::Close);
            }
            input.events.extend(typed.map(|t| egui::Event::Text(t.into())));
            let Window { ctx, app, .. } = w;
            let ctx = ctx.clone();
            let mut out = ctx.run_ui(input, |ui| {
                app.close_path(ui.ctx());
                app.write_the_field(ui.ctx());
                let mut text = shown.borrow_mut();
                let r = ui.add(egui::TextEdit::singleline(&mut *text).id(alt));
                if typed.is_some() && !r.has_focus() {
                    r.request_focus();
                }
                if r.lost_focus() {
                    app.session.execute("shape.altText", &json!({"text": text.clone()})).unwrap();
                }
                crate::dialogs::show(app, ui.ctx());
            });
            out.textures_delta.clear(); // not painted
            for command in out.viewport_output.get(&ViewportId::ROOT).map(|o| o.commands.clone()).unwrap_or_default() {
                match command {
                    ViewportCommand::Visible(on) => w.visible = on,
                    ViewportCommand::Close => w.close = true,
                    _ => {}
                }
            }
        };
        if field {
            frame(&mut w, Some(""));
            frame(&mut w, Some("Typed"));
            assert!(!w.app.session.documents()[0].is_dirty(), "{case}: still a draft in the field");
        } else {
            w.app.session.execute("text.edit", &json!({"id": id})).unwrap();
            w.app.session.execute("text.insert", &json!({"text": "Typed"})).unwrap();
        }
        if quit {
            let ctx = w.ctx.clone();
            w.app.request_quit(&ctx);
        }
        w.close = true;
        for _ in 0..5 {
            frame(&mut w, None);
        }
        assert!(w.visible && w.app.asks_to_close(), "{case}: it asks");
        let kept = serde_json::to_string(&w.app.session.documents()[0].doc).unwrap();
        assert!(kept.contains("Typed"), "{case}: the text is in the presentation");
        let _ = std::fs::remove_file(file);
    }
}

/// The command search takes the focus back in every frame: the close waits for it once, not for ever.
/// A hidden window is asked for the frame in which a field writes its text.
#[test]
fn a_field_that_keeps_the_focus_does_not_hold_the_close_for_ever() {
    let mut w = Window::new();
    let mut close = true;
    let (mut hides, mut paints, mut frames) = (false, false, 0);
    while !hides && frames < 10 {
        frames += 1;
        let mut input = RawInput::default();
        if std::mem::take(&mut close) && frames > 2 {
            input.viewports.entry(ViewportId::ROOT).or_default().events.push(ViewportEvent::Close);
        }
        close |= frames == 2;
        let Window { ctx, app, .. } = &mut w;
        let mut out = ctx.clone().run_ui(input, |ui| {
            app.close_path(ui.ctx());
            app.write_the_field(ui.ctx());
            ui.add(egui::TextEdit::singleline(&mut String::new()).id(egui::Id::unique("search"))).request_focus();
        });
        out.textures_delta.clear(); // not painted
        for command in out.viewport_output.get(&ViewportId::ROOT).map(|o| o.commands.clone()).unwrap_or_default() {
            close |= command == ViewportCommand::Close;
            hides |= command == ViewportCommand::Visible(false);
            paints |= command == ViewportCommand::RequestPaintWhileHidden;
        }
    }
    assert!(hides && w.app.without_window(), "the window closes");
    assert!(paints, "a hidden window draws the frame it waits for");
}

/// The question that a close brings up is announced once, for the app to come to the front with it.
#[test]
fn the_question_brings_the_app_forward_once() {
    let mut w = Window::new();
    w.change();
    assert!(!w.app.take_close_question());
    w.quit();
    assert!(w.app.asks_to_close() && w.app.take_close_question());
    w.frames(2);
    assert!(!w.app.take_close_question());
    w.answer(None);
    w.quit();
    assert!(w.app.take_close_question(), "and again the next time");
}
