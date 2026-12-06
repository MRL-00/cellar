//! Updater: opt-in manifest check, then a signed download and install.

use cellar_app_core::domain::updater_core::{
    UpdateEvent, UpdateStatus, check, download_and_install,
};

use crate::runtime_bridge::AppEvent;
use crate::state::CellarApp;

impl CellarApp {
    /// Ask GitHub for the latest manifest. Never runs unless the user asks.
    pub fn check_for_updates(&mut self) {
        if !self.modals.updater.status.can_check() {
            return;
        }
        self.modals.updater.status = UpdateStatus::Checking;
        let bridge = self.bridge();
        self.runtime.spawn(async move {
            let result = check(env!("CARGO_PKG_VERSION")).await;
            bridge.send(AppEvent::UpdateCheckFinished { result });
        });
    }

    /// Download, verify, and stage the available update.
    pub fn install_update(&mut self) {
        let Some(update) = self.modals.updater.available().cloned() else {
            return;
        };
        if !self.modals.updater.status.can_install() {
            self.modals.updater.status =
                UpdateStatus::Error("Installing needs the packaged app bundle".into());
            return;
        }
        self.modals.updater.status = UpdateStatus::Downloading(0.0);
        self.modals.updater.installing = true;
        let bridge = self.bridge();
        self.runtime.spawn(async move {
            let progress = bridge.clone();
            let report = move |event: UpdateEvent| match event {
                UpdateEvent::Downloading(fraction) => {
                    progress.send(AppEvent::UpdateInstallProgress { fraction });
                }
                UpdateEvent::Installing => {
                    progress.send(AppEvent::UpdateInstallProgress { fraction: 1.0 });
                }
            };
            let result = download_and_install(&update, report)
                .await
                .map(|path| path.display().to_string())
                .map_err(|error| error.to_string());
            bridge.send(AppEvent::UpdateInstalled { result });
        });
    }

    /// Hide the toast for this version without reinstalling later.
    pub fn dismiss_update(&mut self) {
        if let Some(update) = self.modals.updater.available() {
            self.modals.updater.dismissed_version = Some(update.version.clone());
        }
    }
}
