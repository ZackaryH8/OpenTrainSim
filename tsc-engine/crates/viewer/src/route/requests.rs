//! What a scenario's script asks of the camera, the task list and the sound
//! (spec: `scenarios.md`, "Named objects and placed cameras").

use script::Request;

use super::*;
use crate::camera::{Stop, Subject, View};

/// The names scripts have for the game's cameras.
const VIEWS: [(&str, View); 8] = [
    ("ExternalCamera", View::Front),
    ("TrackSideCamera", View::Trackside),
    ("CouplingCamera", View::Coupling),
    ("CarriageCamera", View::Passenger),
    ("YardCamera", View::Yard),
    ("CabCamera", View::Cab),
    ("HeadOutCamera", View::HeadOut),
    ("FreeCamera", View::Free),
];

impl RouteView {
    /// Does what the script has asked for since the last frame.
    pub(super) fn answer(&mut self, rig: &mut Rig) {
        if let Some(mut saved) = self.saved_camera.take() {
            rig.keep(&mut saved);
        }
        let Some(drive) = self.drive_mut() else {
            return;
        };
        drive.scenario().borrow_mut().flying = rig.view() == View::Free;
        for request in drive.take_requests() {
            match request {
                Request::Unhide(index) => {
                    let task = self.task.as_mut();
                    let shown = task.is_some_and(|task| {
                        let at = task.order.get(index).copied().flatten();
                        at.is_some_and(|at| task.timetable.unhide(at))
                    });
                    if !shown {
                        eprintln!("the script shows task {index}, which there is not");
                    }
                }
                Request::Camera { name, seconds } => self.use_camera(rig, &name, seconds),
                Request::LookAt(name) => {
                    if let Some((subject, at)) = self.find_subject(&name) {
                        rig.look_at(subject, at);
                    }
                }
                Request::JumpTo([longitude, latitude, above]) => {
                    if let Some(projection) = &self.source.route.properties.projection {
                        let place = projection.place(longitude.into(), latitude.into());
                        let mut at = DVec3::new(place[0], 0.0, place[1]);
                        at.y = self.height(at).unwrap_or(0.0) + f64::from(above);
                        rig.jump_to(at);
                    }
                }
                Request::LookAtControl {
                    control,
                    seconds,
                    stay,
                    zoom,
                } => match self.control_place(&control) {
                    Some(at) => rig.look_at_control(at, seconds, stay, zoom),
                    None => rig.show(View::Cab, 0.0),
                },
                Request::RestoreCamera(seconds) => rig.look_ahead(seconds),
                Request::PlayDialogue(file) => {
                    let path = self.scenario.as_ref().and_then(|scenario| {
                        let file = file.replace('\\', "/");
                        assets::find_file(&scenario.folder, &format!("En/{file}"))
                    });
                    if let Some(drive) = self.drive_mut() {
                        drive.say(&file, path.as_deref());
                    }
                }
                Request::StopDialogue(file) => {
                    if let Some(drive) = self.drive_mut() {
                        drive.hush(&file);
                    }
                }
            }
        }
    }

    /// Goes to one of the game's cameras, or one the scenario has placed.
    fn use_camera(&self, rig: &mut Rig, name: &str, seconds: f32) {
        let view = VIEWS.iter().find(|(own, _)| own.eq_ignore_ascii_case(name));
        if let Some(&(_, view)) = view {
            return rig.show(view, seconds);
        }
        let scenario = self.scenario.as_ref();
        let Some(place) = scenario.and_then(|scenario| scenario.places.get(name)) else {
            return;
        };
        let stops = place.shots.iter().map(|shot| Stop {
            position: position_of(&shot.placement),
            forward: Vec3::from(shot.placement.axes[2]).normalize_or(Vec3::Z),
            fov: shot.fov.to_radians(),
            seconds: shot.seconds,
        });
        rig.show_path(stops.collect(), seconds);
    }

    /// The object of the scenario with this name, or the vehicle with this number.
    fn find_subject(&self, name: &str) -> Option<(Subject, DVec3)> {
        let place = self.scenario.as_ref()?.places.get(name);
        if let Some(placement) = place.and_then(|place| place.placement) {
            let at = position_of(&placement);
            return Some((Subject::Point(at), at));
        }
        let train = self.train.as_ref()?;
        let drive = train.drive.as_ref()?;
        let others = train.others.iter().enumerate();
        let others = others.map(|(index, stock)| (Some(index), stock));
        std::iter::once((None, &train.stock))
            .chain(others)
            .find_map(|(of, stock)| {
                let numbers = drive.numbers(of);
                let index = numbers.iter().position(|number| number == name)?;
                let at = stock.cars.get(index)?.place?.position;
                Some(match of {
                    None => (Subject::Vehicle(index), at),
                    Some(_) => (Subject::Point(at), at),
                })
            })
    }

    /// Where a control of the cab is, in the axes of the driven vehicle.
    fn control_place(&self, control: &str) -> Option<Vec3> {
        let train = self.train.as_ref()?;
        let node = train.drive.as_ref()?.cab_node_of(control)?;
        let cab = train.cab.iter();
        let cab = cab.map(|(model, ..)| (model.nodes(), Mat4::IDENTITY, train.cab_pose.as_ref()));
        let parts = train.cab_parts.iter();
        let parts = parts.map(|part| (part.model.nodes(), part.matrix, Some(&part.pose)));
        cab.chain(parts).find_map(|(model, matrix, pose)| {
            let node = model.node_matrix(Some(model.find_node(node)?), pose);
            Some((matrix * node).w_axis.truncate())
        })
    }
}

/// X, height and Z, metres.
fn position_of(placement: &world::Placement) -> DVec3 {
    let [x, z] = placement.position.metres();
    DVec3::new(x, f64::from(placement.height), z)
}
