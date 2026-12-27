//! Asking to pass a signal at danger, and what the player is told of it (spec: `signalling.md`,
//! "Request to pass at danger").

use signalling::Permission;

use super::RouteView;
use crate::popup::Popup;

/// Seconds the answer stays.
const SHOWN: f64 = 10.0;

impl RouteView {
    /// Asks to pass the next signal ahead or behind at danger. Nothing is said if there is none
    /// or it is not at danger.
    pub fn request_pass(&mut self, behind: bool) {
        let task = self.task.as_ref();
        let wanted = task.map_or_else(Vec::new, |task| task.timetable.to_couple());
        let any = self.scenario.as_ref().is_none_or(|own| own.free_roam);
        let Some(train) = &mut self.train else {
            return;
        };
        let which = if behind { "behind" } else { "ahead" };
        match train.request_pass(behind, &wanted, any) {
            Some(Permission::Approved) => self.say_of_signal(format!(
                "You may pass the signal {which} at danger. This holds for two minutes."
            )),
            Some(Permission::Denied) => {
                self.say_of_signal(format!("You may not pass the signal {which}."));
            }
            Some(Permission::NotNeeded) | None => {}
        }
    }

    /// Tells the player when a permission has run out unused.
    pub(super) fn watch_permission(&mut self) {
        let signals = self.train.as_mut().and_then(|own| own.signals.as_mut());
        if signals.is_some_and(crate::signals::Signals::take_expired) {
            self.say_of_signal("The permission to pass the signal has run out.".to_owned());
        }
    }

    fn say_of_signal(&mut self, text: String) {
        self.popups.push(Popup {
            title: "Signal at danger".to_owned(),
            paragraphs: vec![text],
            left: Some(SHOWN),
            ..Popup::default()
        });
    }
}
