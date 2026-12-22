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

/// The state of the window's close.
#[derive(Default)]
pub(crate) struct LastWindow {
    /// The app goes on without a window when it closes.
    keeps_app: bool,
    /// The app is quitting: its window's close ends it.
    quitting: bool,
    /// The question about unsaved changes was open after the last frame.
    asking: bool,
    /// No window is open.
    none: bool,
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
        self.last_window.none
    }

    /// Opens the window when it is closed: on the start screen, or on the presentation that was
    /// just opened. Does nothing while it is open.
    pub fn show_a_window(&mut self, ctx: &egui::Context) {
        if !std::mem::take(&mut self.last_window.none) {
            return;
        }
        // macOS ignores Focus for a hidden or minimized window, so it is shown first.
        for command in [ViewportCommand::Visible(true), ViewportCommand::Minimized(false), ViewportCommand::Focus] {
            ctx.send_viewport_cmd_to(ViewportId::ROOT, command);
        }
        ctx.request_repaint_of(ViewportId::ROOT);
    }

    /// Quit: ends the app once each unsaved presentation is answered for; Cancel stops it.
    pub fn request_quit(&mut self, ctx: &egui::Context) {
        self.last_window.quitting = true;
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
        // An agent opened a presentation while no window was open.
        if self.last_window.none && !self.session.documents().is_empty() {
            self.show_a_window(ctx);
        }
    }

    /// After the close path, once per frame.
    pub(crate) fn after_close_path(&mut self) {
        self.last_window.asking = self.asks_to_close();
    }

    /// Whether the window's close is the end of the app: after a quit, or where the app does not stay.
    pub(crate) fn close_ends_the_app(&self) -> bool {
        self.last_window.quitting || !self.last_window.keeps_app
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
        self.show = None;
        self.doc_window = None;
        if self.asks_to_close() {
            self.dialog = None;
        }
        self.last_window.none = true;
        ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Visible(false));
        log::info!("no window is open; the app stays in the Dock");
    }
}
