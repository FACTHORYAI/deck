//! What happens when the window closes: part of the Facthory patch set (`facthory/dock/`), not of
//! upstream.
//!
//! Upstream quits when its window closes. On macOS an app stays in the Dock instead until it is
//! quit, and a click on its icon opens the window again, on the start screen; so does a
//! presentation opened from the Finder. The window is hidden in between, with no presentation
//! open: eframe goes on running the app's logic for a hidden window. Windows and Linux keep
//! upstream's way ([`SlideApp::keep_running_without_window`] is not called there).
//!
//! A close asks about unsaved changes as before (`SlideApp::close_path`, the "quit" dialog);
//! what follows it is decided here: the end of the app after [`SlideApp::request_quit`],
//! otherwise the end of the window alone.

use craft_ui::shell::embed::CloseDecision;
use egui::{ViewportCommand, ViewportId};

use crate::SlideApp;

/// How long the window waits for the end of full screen before it hides, in seconds: longer than
/// macOS takes.
const LEAVES_FULL_SCREEN: f64 = 3.0;

/// The side fields (alt text, notes, names, properties) write their text into the presentation as
/// they lose the focus, which a close does not take from them.
#[derive(Default, PartialEq)]
enum Field {
    #[default]
    None,
    /// The close waits for the next frame, which takes the focus from the field.
    Waits,
    /// It has, and the close comes again.
    Written,
}

/// The state of the window's close.
#[derive(Default)]
pub(crate) struct LastWindow {
    /// The app goes on without a window when it closes.
    keeps_app: bool,
    /// The app is quitting: its window's close ends it.
    quitting: bool,
    /// The question about unsaved changes was open after the last frame.
    asking: bool,
    /// ... and has come up.
    shows: bool,
    /// No window is open.
    none: bool,
    /// The window is in full screen, or on its way out of it.
    fills_screen: bool,
    /// Text still being typed in a field, when a close finds one.
    field: Field,
    /// The window has closed and is hidden once it has left full screen, since then.
    hides_since: Option<f64>,
}

impl SlideApp {
    /// The app stays when its window closes, as macOS apps do. Call it once, at start; only for a
    /// host that calls [`SlideApp::show_a_window`] when the Dock icon is clicked.
    pub fn keep_running_without_window(&mut self) {
        self.last_window.keeps_app = true;
    }

    /// Starts with no window, after an update that was installed while none was open.
    pub fn start_without_window(&mut self, ctx: &egui::Context) {
        if self.last_window.keeps_app && self.session.documents().is_empty() {
            self.leave_without_window(ctx);
        }
    }

    /// Whether the app runs with no window open, and so with no presentation.
    pub fn without_window(&self) -> bool {
        self.last_window.none && self.last_window.hides_since.is_none()
    }

    /// Tells whether the window is in full screen or still leaving it, each frame.
    pub fn fills_screen(&mut self, on: bool) {
        self.last_window.fills_screen = on;
    }

    /// Opens the window when it is closed: on the start screen, or on the presentation that was
    /// just opened. Does nothing while it is open.
    pub fn show_a_window(&mut self, ctx: &egui::Context) {
        if !std::mem::take(&mut self.last_window.none) {
            return;
        }
        self.last_window.hides_since = None;
        // macOS ignores Focus for a hidden or minimized window, so it is shown first.
        for command in [ViewportCommand::Visible(true), ViewportCommand::Minimized(false), ViewportCommand::Focus] {
            ctx.send_viewport_cmd_to(ViewportId::ROOT, command);
        }
        ctx.request_repaint_of(ViewportId::ROOT);
    }

    /// Quit: ends the app once each unsaved presentation is answered for; Cancel stops it.
    pub fn request_quit(&mut self, ctx: &egui::Context) {
        self.last_window.quitting = true;
        if self.session.documents().iter().any(|d| d.is_dirty()) || typing_in_a_field(ctx) {
            // The question shows in the window: not in a minimized one.
            for command in [ViewportCommand::Minimized(false), ViewportCommand::Focus] {
                ctx.send_viewport_cmd_to(ViewportId::ROOT, command);
            }
        }
        ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
    }

    /// Whether the app is quitting, or asks about unsaved presentations.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn quitting(&self) -> bool {
        self.last_window.quitting || self.asks_to_close()
    }

    pub(crate) fn asks_to_close(&self) -> bool {
        self.dialog.as_ref().is_some_and(|d| d.id == "quit")
    }

    /// Before the close path, once per frame: a question that went without an answer (Cancel,
    /// Escape, a save that failed) stops the quit, so the next close is the window's own again.
    pub(crate) fn before_close_path(&mut self, ctx: &egui::Context) {
        if self.last_window.asking && !self.asks_to_close() && !self.quit_confirmed {
            self.last_window.quitting = false;
        }
        self.hide_the_window(ctx);
        // An agent opened a presentation while no window was open.
        if self.last_window.none && !self.session.documents().is_empty() {
            self.show_a_window(ctx);
        }
    }

    /// After the close path, once per frame.
    pub(crate) fn after_close_path(&mut self) {
        let asks = self.asks_to_close();
        self.last_window.shows |= asks && !self.last_window.asking;
        self.last_window.asking = asks;
    }

    /// Whether the question about unsaved changes has come up since the last call: it has to be
    /// seen, also while the app is hidden.
    pub fn take_close_question(&mut self) -> bool {
        std::mem::take(&mut self.last_window.shows)
    }

    /// Whether the window's close is the end of the app: after a quit, or where the app does not stay.
    pub(crate) fn close_ends_the_app(&self) -> bool {
        self.last_window.quitting || !self.last_window.keeps_app
    }

    /// The window was asked to close: whether that waits for a field to write its text first. Before
    /// the presentations are looked at, so that the text is asked about like any other change.
    pub(crate) fn a_field_holds_the_close(&mut self, ctx: &egui::Context) -> bool {
        let written = std::mem::take(&mut self.last_window.field) == Field::Written;
        if written || self.quit_confirmed || self.last_window.none || !typing_in_a_field(ctx) {
            return false;
        }
        self.last_window.field = Field::Waits;
        // A hidden app draws nothing, and the field writes its text as it is drawn.
        ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::RequestPaintWhileHidden);
        ctx.request_repaint_of(ViewportId::ROOT);
        true
    }

    /// Before the interface is drawn: takes the focus from the field a close waits for, which
    /// writes its text as it is drawn, and closes again.
    pub(crate) fn write_the_field(&mut self, ctx: &egui::Context) {
        if self.last_window.field != Field::Waits {
            return;
        }
        self.last_window.field = Field::Written;
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
        ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
    }

    /// The window was asked to close and every presentation is answered for.
    pub(crate) fn close_window(&mut self, ctx: &egui::Context) -> CloseDecision {
        if self.close_ends_the_app() {
            return CloseDecision::Close;
        }
        self.leave_without_window(ctx);
        CloseDecision::Hold
    }

    fn leave_without_window(&mut self, ctx: &egui::Context) {
        while !self.session.documents().is_empty() {
            self.session.close_document(0);
        }
        self.quit_confirmed = false;
        self.end_show(ctx);
        self.doc_window = None;
        if self.asks_to_close() {
            self.dialog = None;
        }
        self.last_window.none = true;
        if self.last_window.fills_screen {
            // Hidden in full screen, its black space would stay behind on macOS.
            ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Fullscreen(false));
        }
        self.last_window.hides_since = Some(ctx.input(|i| i.time));
        self.hide_the_window(ctx);
        log::info!("no window is open; the app stays in the Dock");
    }

    /// Hides the window that has closed, once it has left full screen.
    fn hide_the_window(&mut self, ctx: &egui::Context) {
        let Some(since) = self.last_window.hides_since else { return };
        let left = since + LEAVES_FULL_SCREEN - ctx.input(|i| i.time);
        if self.last_window.fills_screen && left > 0.0 {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
            return;
        }
        self.last_window.hides_since = None;
        ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Visible(false));
    }

    /// Ends a running slide show as its own end does, for the question about unsaved changes or a
    /// window that closes: the window leaves full screen, the presenter's window and the sound go.
    pub(crate) fn end_show(&mut self, ctx: &egui::Context) {
        let Some(show) = self.show.take() else { return };
        if let Some(host) = self.services.presenter.as_mut() {
            host.close();
        }
        self.media.stop_owned(crate::media::Owner::Show);
        if !show.reading {
            ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Fullscreen(false));
        }
    }
}

/// Whether a text field has the focus. Text on the slide is not one: it goes into the presentation
/// as it is typed.
fn typing_in_a_field(ctx: &egui::Context) -> bool {
    ctx.memory(|m| m.focused()).is_some_and(|id| egui::TextEdit::load_state(ctx, id).is_some())
}
