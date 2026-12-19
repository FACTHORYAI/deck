//! Updates in Facthory Deck: part of the Facthory patch set (`facthory/update/`), copied over
//! upstream's `dialogs/updates_ui.rs` when the brand is applied. Upstream's update flow
//! (craft-update) checks and installs the upstream apps' releases, so it is not built in. The app
//! updates itself through `facthory_update` instead, which reads our releases' feed once a day and
//! installs a new version as the app quits. Help ▸ Check for Updates… opens the latest release's
//! page.

use crate::SlideApp;

const RELEASES: &str = "https://github.com/FACTHORYAI/deck/releases/latest";

#[derive(Default)]
pub(crate) struct Runtime {
    /// Help ▸ Check for Updates… was chosen; the next frame opens the releases page.
    open_releases: bool,
}

/// Upstream's check at start; `facthory_update` decides when to check.
pub(crate) fn enable(_app: &mut SlideApp) {}

/// Help ▸ Check for Updates…: the releases page opens on the next frame. Upstream's answers with a
/// `Result` (a refusal in a Nightly); this one never refuses.
pub(crate) fn request_check(app: &mut SlideApp) -> Result<(), String> {
    app.updates_rt.open_releases = true;
    Ok(())
}

pub(crate) fn tick(_app: &mut SlideApp, _ctx: &egui::Context) {}

/// Upstream starts the helper of a ready update here; `facthory_update::on_exit` installs ours.
pub(crate) fn start_pending_update(_app: &mut SlideApp) {}

pub(crate) fn show(app: &mut SlideApp, ctx: &egui::Context) {
    if std::mem::take(&mut app.updates_rt.open_releases) {
        ctx.open_url(egui::OpenUrl::new_tab(RELEASES));
    }
}
