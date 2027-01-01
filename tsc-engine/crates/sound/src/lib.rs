//! The sound system (spec: `tsc-spec/specs/sound.md`): samples, sound control files, the
//! controller-driven runtime that decides what plays, and a software mixer with a thread of its own.

mod curve;
mod dav;
#[cfg(any(windows, target_os = "macos"))]
mod device;
mod efx;
#[cfg(any(windows, target_os = "macos", test))]
mod feed;
mod mixer;
mod mixing;
mod output;
#[cfg(not(any(windows, target_os = "macos")))]
mod pipe;
mod playback;
mod proxy;
#[cfg(any(windows, target_os = "macos", test))]
mod queue;
mod reverb;
mod runtime;
mod tone;

pub use curve::Curve;
pub use dav::{Sample, SampleError, decode};
#[cfg(any(windows, target_os = "macos"))]
pub use device::Player;
pub use efx::{EaxReverb, LowPass, Occlusion, Reverb};
pub use output::write_wav;
#[cfg(not(any(windows, target_os = "macos")))]
pub use pipe::Player;
pub use proxy::{
    Ambient, Chain, Condition, Group, GroupAction, Loop, Modifier, ModifierKind, Oneshot,
    PlayState, ProxyControl, ProxyError, Revision, Sound, SoundKind, Trigger,
};
pub use runtime::{
    Config, InstanceId, Listener, ProxyId, SampleSource, SoundSystem, SourceState, Stats,
    component_due,
};
