//! The sounds of objects standing by the line: the scenery's ambience, which comes and goes with
//! its tile, and what scripts speak to, such as a level crossing's bell (spec: `sound.md`,
//! "Sounds by the line").

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use glam::DVec3;
use signalling::PartId;
use sound::{ProxyControl, ProxyId, SoundSystem, SourceState};
use world::Guid;

/// An animation an object plays all the time, which its sounds may follow.
#[derive(Debug, Clone, PartialEq)]
pub struct Cycle {
    /// `AnimationTime_<name>`.
    pub controller: String,
    /// Seconds.
    pub length: f32,
    /// Where it is now.
    pub time: f32,
}

/// A sound component on the ground.
struct Placed {
    /// The scenery tile it is of; `None` for the objects scripts run, which stay.
    tile: Option<[i32; 2]>,
    cycle: Option<Cycle>,
    object: Guid,
    /// Which part of the object it is.
    part: PartId,
    /// Its script has not switched it off.
    on: bool,
    control: Arc<ProxyControl>,
    position: DVec3,
    /// Made when first brought up to date, and kept: what it was told stays with it.
    proxy: Option<ProxyId>,
    /// What `SetParameter` last gave each controller.
    parameters: Vec<(String, f32)>,
}

#[derive(Default)]
pub struct PlacedSounds(Vec<Placed>);

impl PlacedSounds {
    pub fn add(
        &mut self,
        tile: Option<[i32; 2]>,
        object: Guid,
        part: PartId,
        control: Arc<ProxyControl>,
        position: DVec3,
        cycle: Option<Cycle>,
    ) {
        self.0.push(Placed {
            tile,
            cycle,
            object,
            part,
            on: true,
            control,
            position,
            proxy: None,
            parameters: Vec::new(),
        });
    }

    /// Stops and forgets those whose tile is not one to `keep`.
    pub fn retain(&mut self, system: &mut SoundSystem, keep: impl Fn(Option<[i32; 2]>) -> bool) {
        self.0.retain(|placed| {
            let kept = keep(placed.tile);
            if !kept && let Some(proxy) = placed.proxy {
                system.remove_proxy(proxy);
            }
            kept
        });
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// What the script of `object` has told its sounds, by part and name, and which of its parts
    /// it has switched off.
    pub fn tell(
        &mut self,
        object: Guid,
        parameters: &BTreeMap<(PartId, String), f32>,
        off: &BTreeSet<PartId>,
    ) {
        for placed in self.0.iter_mut().filter(|placed| placed.object == object) {
            placed.on = !off.contains(&placed.part);
            let told = parameters.iter().filter(|((of, _), _)| *of == placed.part);
            placed.parameters.clear();
            placed
                .parameters
                .extend(told.map(|((_, name), &value)| (name.clone(), value)));
        }
    }

    /// Switches off those whose part its object's script has switched off, and on the others.
    pub fn switch(&mut self, is_off: impl Fn(Guid, &[usize]) -> bool) {
        for placed in &mut self.0 {
            placed.on = !is_off(placed.object, &placed.part);
        }
    }

    /// Tells the sound system where they are from the camera and what they have been told,
    /// `seconds` after the last time. The system's update comes after.
    pub fn update(&mut self, system: &mut SoundSystem, camera: DVec3, seconds: f32) {
        let tile = |metres: f64| (metres / 1024.0).floor();
        for placed in &mut self.0 {
            if let Some(cycle) = &mut placed.cycle {
                cycle.time = (cycle.time + seconds) % cycle.length;
            }
            // One switched off is stopped, and starts anew when it is on again.
            if !placed.on {
                if let Some(proxy) = placed.proxy.take() {
                    system.remove_proxy(proxy);
                }
                continue;
            }
            // Silent more than three tiles from the camera's, as a vehicle's are.
            let near = (tile(placed.position.x) - tile(camera.x)).abs() <= 3.0
                && (tile(placed.position.z) - tile(camera.z)).abs() <= 3.0;
            if !near && placed.proxy.is_none() {
                continue;
            }
            let proxy = *placed.proxy.get_or_insert_with(|| {
                let proxy = system.add_proxy(placed.control.clone(), SourceState::default());
                // An object that is no rail vehicle takes the ambient and pause volumes.
                system.set_group_mask(proxy, 7);
                proxy
            });
            system.set_enabled(proxy, near);
            system.set_source(
                proxy,
                SourceState {
                    alive: true,
                    position: (placed.position - camera).as_vec3().into(),
                    velocity: [0.0; 3],
                    speed: 0.0,
                },
            );
            for (name, value) in &placed.parameters {
                system.set_controller(proxy, name, *value);
            }
            if let Some(cycle) = &placed.cycle {
                system.set_controller(proxy, &cycle.controller, cycle.time);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sound::{Config, Sample, SampleSource};

    struct Silence;

    impl SampleSource for Silence {
        fn load(&self, _: &str) -> Option<Arc<Sample>> {
            let mut wav = b"RIFF\x2c\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
            wav.extend_from_slice(b"\x22\x56\0\0\x44\xac\0\0\x02\0\x10\0data\x08\0\0\0");
            wav.extend_from_slice(&[0; 8]);
            sound::decode(&wav).ok().map(Arc::new)
        }
    }

    const BELL: &str = r#"<kLoud-cProxyControlLoader xmlns:d="http://www.kuju.com/TnT/2003/Delta"
        d:version="1.0"><ProxyControl><cGenericAudioControl>
        <ActivationDistance d:type="sFloat32">50</ActivationDistance>
        <Sound><kLoud-cSingleSampleSound d:id="1"><Name d:type="cDeltaString">Bell</Name>
          <IsLooped d:type="bool">1</IsLooped>
          <BaseVolume d:type="sFloat32">1</BaseVolume>
          <Sample><kLoud-cSampleID><Filename d:type="cDeltaString">bell.dav</Filename>
          </kLoud-cSampleID></Sample>
        </kLoud-cSingleSampleSound></Sound>
        <Loop><kLoud-cControlledLoop><PlayState d:type="cDeltaString">BOTH</PlayState>
          <Sound d:type="ref">1</Sound>
          <ControllerName d:type="cDeltaString">CrossingSound</ControllerName>
          <LoopCondition d:type="cDeltaString">ValueInRange</LoopCondition>
          <ActiveRangeStartValue d:type="sFloat32">0.5</ActiveRangeStartValue>
          <ActiveRangeEndValue d:type="sFloat32">1</ActiveRangeEndValue>
        </kLoud-cControlledLoop></Loop>
    </cGenericAudioControl></ProxyControl></kLoud-cProxyControlLoader>"#;

    fn bell(value: f32) -> BTreeMap<(PartId, String), f32> {
        [((vec![0], "CrossingSound".to_owned()), value)].into()
    }

    #[test]
    fn a_bell_rings_near_it_while_its_script_says_to() {
        let control = Arc::new(ProxyControl::read(BELL.as_bytes()).unwrap());
        let mut system = SoundSystem::new(Config::default(), Box::new(Silence));
        let mut sounds = PlacedSounds::default();
        let object = Guid([1, 0]);
        let at = DVec3::new(5000.0, 0.0, 0.0);
        sounds.add(None, object, vec![0], control, at, None);
        let mut ringing = |sounds: &mut PlacedSounds, at: f64| {
            sounds.update(&mut system, DVec3::new(at, 0.0, 0.0), 0.1);
            system.update(0.1);
            system.render(&mut [0.0; 64]);
            !system.playing().is_empty()
        };
        assert!(!ringing(&mut sounds, 4990.0));
        let none = BTreeSet::new();
        sounds.tell(object, &bell(1.0), &none);
        assert!(ringing(&mut sounds, 4990.0));
        // Past its activation distance, and back.
        assert!(!ringing(&mut sounds, 4900.0));
        assert!(ringing(&mut sounds, 4990.0));
        sounds.tell(object, &bell(1.0), &[vec![0]].into());
        assert!(!ringing(&mut sounds, 4990.0));
        sounds.tell(object, &bell(1.0), &none);
        assert!(ringing(&mut sounds, 4990.0));
        sounds.tell(object, &bell(0.0), &none);
        assert!(!ringing(&mut sounds, 4990.0));
        sounds.tell(object, &bell(1.0), &none);
        sounds.switch(|of, part| of == object && part == [0]);
        assert!(!ringing(&mut sounds, 4990.0));
        sounds.switch(|_, _| false);
        assert!(ringing(&mut sounds, 4990.0));
    }

    #[test]
    fn a_tiles_sounds_go_with_it() {
        let control = Arc::new(ProxyControl::read(BELL.as_bytes()).unwrap());
        let mut system = SoundSystem::new(Config::default(), Box::new(Silence));
        let mut sounds = PlacedSounds::default();
        let object = Guid([1, 0]);
        for tile in [Some([0, 0]), Some([1, 0]), None] {
            sounds.add(tile, object, vec![0], control.clone(), DVec3::ZERO, None);
        }
        sounds.tell(object, &bell(1.0), &BTreeSet::new());
        sounds.update(&mut system, DVec3::ZERO, 0.1);
        system.update(0.1);
        assert_eq!(system.playing().len(), 3);
        sounds.retain(&mut system, |tile| tile != Some([0, 0]));
        system.update(0.1);
        system.render(&mut [0.0; 8192]);
        system.update(0.1);
        assert_eq!((sounds.len(), system.playing().len()), (2, 2));
    }
}
