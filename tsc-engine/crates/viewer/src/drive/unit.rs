//! A vehicle's scripted half: its object, levers and animations, and reading them from its blueprint.

use world::{CouplingBlueprint, Doorway};

use super::*;

/// The scripted half of one vehicle of a train.
pub struct Unit {
    pub(super) object: Rc<RefCell<VehicleObject>>,
    /// Faces the back of the train.
    pub(super) flipped: bool,
    pub(super) animator: Animator,
    /// How the lamp nodes of its model were last set.
    pub(super) lamps: Option<headlights::LampNodes>,
    /// Its right, up and forward in the world.
    pub(super) axes: Mat3,
    pub(super) path: PathBuf,
    pub(super) opened: Rc<Opened>,
    /// What is in its holds and tanks.
    pub(super) loads: Vec<Load>,
    /// The speed of each power unit while the computer drives.
    pub(super) rpm: Vec<f32>,
    pub(super) exhaust: Exhaust,
}

/// What a vehicle's blueprint file gives every vehicle of its kind.
pub(super) struct Opened {
    pub car: Car,
    pub blueprint: Arc<VehicleBlueprint>,
    pub sim_script: Option<String>,
    pub stores: Stores,
    pub dials: Dials,
    pub exhausts: Exhausts,
    /// What it holds, and the animations of each of those.
    children: Option<Children>,
    wheels: Vec<(String, f32)>,
    /// The doors its passengers use.
    pub doorways: Vec<Doorway>,
    /// At its own front and back.
    couplings: [Option<CouplingBlueprint>; 2],
}

/// Reads vehicles, each blueprint once.
pub(super) struct Opener {
    pub library: Arc<Library>,
    opened: HashMap<PathBuf, Rc<Opened>>,
    numbering: HashMap<String, Vec<u32>>,
    /// The input mappers of each pack gone through so far.
    pub mappers: HashMap<assets::Pack, Mappers>,
    seed: u32,
}

impl Opener {
    pub fn new(library: Arc<Library>) -> Self {
        Self {
            library,
            opened: HashMap::new(),
            numbering: HashMap::new(),
            mappers: HashMap::new(),
            seed: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .subsec_nanos(),
        }
    }

    pub fn open(&mut self, path: &Path) -> Result<Rc<Opened>> {
        if let Some(opened) = self.opened.get(path) {
            return Ok(opened.clone());
        }
        let library = &self.library;
        let (car, blueprint, sim_script, stores, dials) = open_car(library, path)?;
        let children = children_of(library, path);
        let opened = Rc::new(Opened {
            exhausts: Exhausts::of(library, path, children.as_ref()),
            children,
            doorways: doorways_of(path),
            wheels: wheels_of(library, &blueprint),
            couplings: blueprint
                .couplings
                .each_ref()
                .map(|end| read_coupling(library, end.as_ref()?)),
            car,
            blueprint: Arc::new(blueprint),
            sim_script,
            stores,
            dials,
        });
        self.opened.insert(path.to_owned(), opened.clone());
        Ok(opened)
    }

    /// The physics of a train of these vehicles, front to back.
    pub fn consist(&mut self, vehicles: &[Vehicle]) -> Result<Consist> {
        let opened = vehicles
            .iter()
            .map(|vehicle| self.open(&vehicle.blueprint))
            .collect::<Result<Vec<_>>>()?;
        let cars = opened.iter().zip(vehicles).map(|(opened, vehicle)| Car {
            reversed: vehicle.flipped,
            ..opened.car.clone()
        });
        let mut consist = Consist::new(cars.collect());
        let ends =
            |at: usize, towards_front| opened[at].coupling(vehicles[at].flipped, towards_front);
        consist.set_couplers(
            (1..vehicles.len())
                .map(|at| coupler_between(ends(at - 1, false), ends(at, true)))
                .collect(),
        );
        Ok(consist)
    }

    /// A vehicle with its number and animations. Its scripts are loaded afterwards, once the
    /// host knows the train. `object` is the vehicle's if it has been made already.
    pub fn unit(
        &mut self,
        vehicle: &Vehicle,
        object: Option<Rc<RefCell<VehicleObject>>>,
    ) -> Result<Unit> {
        let opened = self.open(&vehicle.blueprint)?;
        let blueprint = &opened.blueprint;
        let object = object.unwrap_or_else(|| {
            VehicleObject::new(ControlSet::new(blueprint.controls.clone())).into_ref()
        });
        // The game randomly chooses among the least-used numbers in a shared CSV list.
        let number = vehicle.number.clone().or_else(|| {
            vehicle_number(
                &self.library,
                &blueprint.numbering_list,
                &mut self.numbering,
                &mut self.seed,
            )
        });
        let animator = {
            let mut object = object.borrow_mut();
            if let Some(number) = number {
                object.set_rv_number(number);
            }
            if let Some(children) = &opened.children {
                children.give(&mut object, &mut self.seed);
            }
            object.state.is_engine = opened.car.engine.is_some();
            object.state.is_dead = vehicle.disabled;
            Animator::new(
                &self.library,
                &blueprint.animations,
                opened.wheels.clone(),
                &mut object,
            )
        };
        Ok(Unit {
            object,
            flipped: vehicle.flipped,
            animator,
            lamps: None,
            axes: Mat3::IDENTITY,
            path: vehicle.blueprint.clone(),
            rpm: opened.dials.units.iter().map(|u| u.idle_rpm).collect(),
            exhaust: Exhaust::new(
                &opened.exhausts,
                opened.children.as_ref().map_or(&[], Children::list),
            ),
            loads: loads(&opened.stores.holds, vehicle.cargo.as_ref()),
            opened,
        })
    }
}

impl Opened {
    /// The coupling at one end of a vehicle of this kind, by the way its train goes.
    fn coupling(&self, flipped: bool, towards_front: bool) -> Option<&CouplingBlueprint> {
        self.couplings[usize::from(towards_front == flipped)].as_ref()
    }
}

impl Unit {
    /// The coupling at its end towards the front or the back of its train.
    pub(super) fn coupling(&self, towards_front: bool) -> Option<&CouplingBlueprint> {
        self.opened.coupling(self.flipped, towards_front)
    }

    pub(super) fn number(&self) -> String {
        self.object.borrow().rv_number.clone()
    }

    /// As the host's list of trains has it.
    pub(super) fn listed(&self) -> (script::ObjectRef, bool) {
        (self.object.clone(), self.flipped)
    }

    /// Loads its script, or the one of its engine simulation. Returns whether it has one that
    /// loaded; one that was there already is left alone.
    pub(super) fn load_script(&self, host: &mut ScriptHost, kind: ScriptKind) -> bool {
        let object: script::ObjectRef = self.object.clone();
        if host.has_script(&object, kind) {
            return true;
        }
        let name = match kind {
            ScriptKind::EngineSim => self.opened.sim_script.as_deref(),
            _ => self.opened.blueprint.script.as_deref(),
        };
        let Some(name) = name else { return false };
        match host.load_path(name, kind, Some(object)) {
            Ok(_) => true,
            Err(error) => {
                eprintln!("script: {error}");
                false
            }
        }
    }
}

/// None if the blueprint says nothing of them.
fn doorways_of(path: &Path) -> Vec<Doorway> {
    let bytes = assets::read_file(path).ok();
    let doors = bytes.and_then(|bytes| Doorway::read_all(&bytes).ok());
    doors.unwrap_or_default()
}

/// What joins two vehicles: the coupling at the back of the first and at the front of the next.
pub(super) fn coupler_between(
    first: Option<&CouplingBlueprint>,
    next: Option<&CouplingBlueprint>,
) -> Coupler {
    let joint = world::Joint::between(first, next);
    Coupler::new(
        joint.min,
        joint.max,
        joint.target,
        joint.spring,
        joint.damping,
    )
}
