//! The lamp nodes of a vehicle's model, which show only while their channel asks for them.

use super::*;

impl Stock {
    /// Shows and hides the lamps on the cars' models as the channels of each change, as
    /// `cRailVehicle::SetLightChannel` does: in between, a script's `ActivateNode` holds. Without
    /// a drive every channel is off. `train` is which it is of the drive's.
    pub fn light_nodes(&mut self, drive: Option<&Drive>, train: Option<usize>) {
        for (index, car) in self.cars.iter_mut().enumerate() {
            let channels = drive.map(|drive| drive.channels(train, index));
            light(car, channels.unwrap_or_default());
        }
    }

    /// Turns off the lamps of cars that have not been set yet, so that none shows before the
    /// game first runs.
    pub(super) fn darken_new_cars(&mut self) {
        for car in self.cars.iter_mut().filter(|car| car.channels.is_none()) {
            light(car, headlights::Channels::default());
        }
    }
}

fn light(car: &mut TrainCar, channels: headlights::Channels) {
    let last = car.channels;
    let Some(nodes) = car.model.as_ref().and_then(|model| model.nodes()) else {
        return;
    };
    car.channels = Some(channels);
    if last == Some(channels) {
        return;
    }
    for name in nodes.names() {
        let Some((channel, state)) = headlights::node(name) else {
            continue;
        };
        if last.is_some_and(|last| last[channel] == channels[channel]) {
            continue;
        }
        let pose = car.pose.get_or_insert_with(|| nodes.rest_pose());
        nodes.show_node(pose, name, channels[channel] == Some(state));
    }
}
