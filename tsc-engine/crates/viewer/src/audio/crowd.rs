//! The murmur of the people on the platform nearest to the camera (spec: `passengers.md`, "Sound").

use std::sync::Arc;

use glam::DVec3;
use sound::{ProxyControl, ProxyId, SoundSystem, SourceState};
use world::Guid;

/// The platform that is heard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlatformCrowd<'a> {
    pub platform: Guid,
    /// Its sound control. Empty for none.
    pub control: &'a str,
    /// The point of its line nearest to the camera.
    pub place: DVec3,
    pub people: usize,
}

/// The one platform that sounds.
struct Heard {
    platform: Guid,
    proxy: ProxyId,
    place: DVec3,
}

#[derive(Default)]
pub(super) struct CrowdSound(Option<Heard>);

impl CrowdSound {
    /// Lets another platform be heard, or the same one from elsewhere, or none.
    pub fn set(
        &mut self,
        system: &mut SoundSystem,
        crowd: Option<PlatformCrowd>,
        load: impl FnOnce(&str) -> Option<Arc<ProxyControl>>,
    ) {
        let platform = crowd.map(|crowd| crowd.platform);
        if let Some(old) = self.0.take_if(|old| Some(old.platform) != platform) {
            system.remove_proxy(old.proxy);
        }
        let Some(crowd) = crowd else {
            return;
        };
        if self.0.is_none() {
            let Some(control) = load(crowd.control) else {
                return;
            };
            let proxy = system.add_proxy(control, SourceState::default());
            system.set_group_mask(proxy, 7);
            self.0 = Some(Heard {
                platform: crowd.platform,
                proxy,
                place: crowd.place,
            });
        }
        if let Some(heard) = &mut self.0 {
            heard.place = crowd.place;
            let people = crowd.people as f32;
            system.set_controller(heard.proxy, "NumberOfPeopleOnPlatform", people);
        }
    }

    /// Tells the sound system where it is from the camera. The system's update comes after.
    pub fn update(&self, system: &mut SoundSystem, camera: DVec3) {
        if let Some(heard) = &self.0 {
            system.set_source(
                heard.proxy,
                SourceState {
                    alive: true,
                    position: (heard.place - camera).as_vec3().into(),
                    velocity: [0.0; 3],
                    speed: 0.0,
                },
            );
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

    /// Heard with five people or more.
    const MURMUR: &str = r#"<kLoud-cProxyControlLoader xmlns:d="http://www.kuju.com/TnT/2003/Delta"
        d:version="1.0"><ProxyControl><cGenericAudioControl>
        <ActivationDistance d:type="sFloat32">50</ActivationDistance>
        <Sound><kLoud-cSingleSampleSound d:id="1"><Name d:type="cDeltaString">Murmur</Name>
          <IsLooped d:type="bool">1</IsLooped>
          <BaseVolume d:type="sFloat32">1</BaseVolume>
          <Sample><kLoud-cSampleID><Filename d:type="cDeltaString">crowd.dav</Filename>
          </kLoud-cSampleID></Sample>
        </kLoud-cSingleSampleSound></Sound>
        <Loop><kLoud-cControlledLoop><PlayState d:type="cDeltaString">BOTH</PlayState>
          <Sound d:type="ref">1</Sound>
          <ControllerName d:type="cDeltaString">NumberOfPeopleOnPlatform</ControllerName>
          <LoopCondition d:type="cDeltaString">ValueInRange</LoopCondition>
          <ActiveRangeStartValue d:type="sFloat32">5</ActiveRangeStartValue>
          <ActiveRangeEndValue d:type="sFloat32">500</ActiveRangeEndValue>
        </kLoud-cControlledLoop></Loop>
    </cGenericAudioControl></ProxyControl></kLoud-cProxyControlLoader>"#;

    #[test]
    fn only_one_platform_is_heard_and_only_with_people() {
        let control = Arc::new(ProxyControl::read(MURMUR.as_bytes()).unwrap());
        let mut system = SoundSystem::new(Config::default(), Box::new(Silence));
        let mut sound = CrowdSound::default();
        let mut playing = |crowd: Option<(u64, &str, usize)>| {
            let crowd = crowd.map(|(id, control, people)| PlatformCrowd {
                platform: Guid([id, 0]),
                control,
                place: DVec3::new(5000.0, 0.0, 0.0),
                people,
            });
            let load = |name: &str| (!name.is_empty()).then(|| control.clone());
            sound.set(&mut system, crowd, load);
            sound.update(&mut system, DVec3::new(4990.0, 0.0, 0.0));
            // Long enough for what was taken away to end.
            for _ in 0..2 {
                system.update(0.1);
                system.render(&mut [0.0; 8192]);
            }
            system.update(0.1);
            system.playing().len()
        };
        assert_eq!(playing(Some((1, "crowd", 2))), 0);
        assert_eq!(playing(Some((1, "crowd", 9))), 1);
        assert_eq!(playing(Some((2, "crowd", 9))), 1);
        // The nearest has no sound: nothing is heard of those further away.
        assert_eq!(playing(Some((3, "", 9))), 0);
        assert_eq!(playing(Some((1, "crowd", 9))), 1);
        assert_eq!(playing(None), 0);
    }
}
