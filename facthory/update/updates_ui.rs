//! Updates in Facthory Deck: part of the Facthory patch set (`facthory/update/`), copied over
//! upstream's `dialogs/updates_ui.rs` when the brand is applied. Upstream's update flow
//! (craft-update) checks and installs the upstream apps' releases, so it is not built in. The app
//! updates itself through `facthory_update` instead, which reads our releases' feed at start and
//! once a day and installs a new version as the app quits. It lives in the app (`main.rs`), which
//! hands it over as an [`Updater`]: Help ▸ Check for Updates… asks it, and the window shows its
//! notice.

use crate::SlideApp;

const RELEASES: &str = "https://github.com/FACTHORYAI/deck/releases/latest";

/// The app's updater, as the interface uses it.
#[derive(Clone, Copy)]
pub struct Updater {
    /// Checks for an update now, and shows how it goes.
    pub check: fn(),
    /// Draws the notice of an update in the window being drawn, in German or in English. The last
    /// argument says that the app is quitting or asks about unsaved presentations. True when the
    /// app is to quit, to install the update and start again.
    pub notice: fn(&egui::Context, bool, bool) -> bool,
    /// The notice is in German: the interface itself is in English only, so the system's language
    /// says.
    pub german: bool,
}

#[derive(Default)]
pub(crate) struct Runtime {
    /// None in a build without the updater: Check for Updates… opens the releases page.
    updater: Option<Updater>,
    /// Help ▸ Check for Updates… was chosen without an updater; the next frame opens the page.
    open_releases: bool,
}

impl SlideApp {
    /// Hands over the app's updater.
    pub fn set_updater(&mut self, updater: Updater) {
        self.updates_rt.updater = Some(updater);
    }
}

/// Upstream's check at start; `facthory_update` decides when to check.
pub(crate) fn enable(_app: &mut SlideApp) {}

/// Help ▸ Check for Updates…. Upstream's answers with a `Result` (a refusal in a Nightly); this
/// one never refuses.
pub(crate) fn request_check(app: &mut SlideApp) -> Result<(), String> {
    match app.updates_rt.updater {
        Some(updater) => (updater.check)(),
        None => app.updates_rt.open_releases = true,
    }
    Ok(())
}

pub(crate) fn tick(_app: &mut SlideApp, _ctx: &egui::Context) {}

/// Upstream starts the helper of a ready update here; `facthory_update::on_exit` installs ours.
pub(crate) fn start_pending_update(_app: &mut SlideApp) {}

/// Once per frame, not during a slide show: the update's notice, or the releases page after a
/// check was chosen without an updater. "Restart to update" quits as Quit does, asking about
/// unsaved presentations.
pub(crate) fn show(app: &mut SlideApp, ctx: &egui::Context) {
    if std::mem::take(&mut app.updates_rt.open_releases) {
        ctx.open_url(egui::OpenUrl::new_tab(RELEASES));
    }
    if let Some(updater) = app.updates_rt.updater
        && (updater.notice)(ctx, updater.german, app.quitting() || app.quit_confirmed)
    {
        app.request_quit(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::Updater;
    use crate::{Services, SlideApp};

    /// Check for Updates… asks the updater, and "Restart to update" in its notice quits the app.
    #[test]
    fn check_for_updates_asks_the_updater_and_its_notice_quits_the_app() {
        use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
        static CHECKS: AtomicUsize = AtomicUsize::new(0);

        let mut app = SlideApp::new(facthorydeck_engine::Session::new(), Services::default());
        for (german, quits) in [(false, false), (true, true)] {
            app.set_updater(Updater {
                check: || {
                    CHECKS.fetch_add(1, SeqCst);
                },
                notice: |_, german, _| german,
                german,
            });
            app.run("app.checkUpdates", serde_json::json!({})).unwrap();
            let ctx = egui::Context::default();
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| super::show(&mut app, ui.ctx()));
            out.textures_delta.clear(); // not painted
            assert_eq!(app.quitting(), quits);
        }
        assert_eq!(CHECKS.load(SeqCst), 2);
    }
}
