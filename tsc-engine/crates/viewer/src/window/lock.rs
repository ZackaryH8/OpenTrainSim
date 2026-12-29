//! `LockControls`: while a scenario holds the controls, the keys and the mouse do nothing to the
//! train or the camera. The menu, the messages and the window's own keys still work.

use super::View;

impl View {
    /// Whether the scenario has taken the controls. What was held is let go of then.
    pub(super) fn is_locked(&mut self) -> bool {
        let drive = self.content.drive_mut();
        let locked = drive.is_some_and(|drive| drive.is_locked());
        if locked && (self.looking || !self.keys.is_empty()) {
            self.drop_keys();
            self.looking = false;
        }
        if locked {
            self.release_hud();
            self.release_cab();
        }
        locked
    }
}
