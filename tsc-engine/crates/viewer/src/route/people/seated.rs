//! The people seated in the carriages: models that are children of the vehicle, which are shown
//! or not.

use super::*;

/// Seconds they take to come or go after a stop.
pub(in crate::route) const AFTER_STOP: f32 = 3.0;

/// How much is seen of the people in a vehicle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::route) struct Seated {
    opacity: f32,
    shown: bool,
    /// Seconds from one to the other.
    fade: f32,
}

impl Default for Seated {
    fn default() -> Self {
        Self {
            opacity: 1.0,
            shown: true,
            fade: AFTER_STOP,
        }
    }
}

impl Seated {
    fn advance(&mut self, seconds: f32) {
        let change = if self.fade > 0.0 {
            seconds / self.fade
        } else {
            1.0
        };
        let change = if self.shown { change } else { -change };
        self.opacity = (self.opacity + change).clamp(0.0, 1.0);
    }
}

/// Whether a child of a vehicle is the people in it.
fn is_seated(name: &str) -> bool {
    let start = name.get(.."passenger".len());
    start.is_some_and(|start| start.eq_ignore_ascii_case("passenger"))
}

impl Stock {
    /// There are people in the train from now on, or none. It takes `fade` seconds to be seen.
    pub fn seat(&mut self, shown: bool, fade: f32) {
        for car in &mut self.cars {
            (car.seated.shown, car.seated.fade) = (shown, fade);
        }
    }

    fn show_seated(&mut self, seconds: f32) {
        for car in &mut self.cars {
            car.seated.advance(seconds);
            let opacity = car.seated.opacity;
            for child in car.text_models.iter_mut().filter(|of| is_seated(&of.name)) {
                let model = child.model.as_ref().and_then(|model| model.nodes());
                // One that nothing has changed is drawn as it is.
                if let (None, false) = (&child.pose, opacity < 1.0) {
                    continue;
                }
                if let Some(nodes) = model {
                    let pose = child.pose.get_or_insert_with(|| nodes.rest_pose());
                    pose.set_opacity(opacity);
                }
            }
        }
    }
}

impl Train {
    /// Lets the people in every train come into sight or go.
    pub(super) fn show_seated(&mut self, seconds: f32) {
        for stock in std::iter::once(&mut self.stock).chain(&mut self.others) {
            stock.show_seated(seconds);
        }
    }

    /// Takes the people out of the trains whose drivers start empty.
    pub(in crate::route) fn seat_all(
        &mut self,
        player: Option<&Consist>,
        others: &[(Option<usize>, Consist)],
    ) {
        let empty = |consist: &Consist| {
            let driver = consist.driver.as_ref();
            driver.is_some_and(|driver| driver.unloaded)
        };
        self.stock.seat(!player.is_some_and(empty), 0.0);
        let waiting = self.traffic.waiting.iter_mut();
        let waiting = waiting.map(|waiting| &mut waiting.stock);
        for stock in self.others.iter_mut().chain(waiting) {
            let mut consists = others.iter();
            let consist = consists.find(|(which, _)| which.is_some() && *which == stock.order);
            stock.seat(!consist.is_some_and(|(_, consist)| empty(consist)), 0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_come_and_go_slowly() {
        let mut seated = Seated::default();
        seated.advance(1.0);
        assert_eq!(seated.opacity, 1.0);
        seated.shown = false;
        seated.advance(1.5);
        assert!((seated.opacity - 0.5).abs() < 1e-5);
        seated.advance(9.0);
        assert_eq!(seated.opacity, 0.0);
        (seated.shown, seated.fade) = (true, 0.0);
        seated.advance(0.01);
        assert_eq!(seated.opacity, 1.0);
    }

    #[test]
    fn only_passengers_are_seated() {
        assert!(is_seated("Passengers1") && is_seated("passenger"));
        assert!(!is_seated("Driver") && !is_seated("Pass") && !is_seated("Bogie1"));
    }
}
