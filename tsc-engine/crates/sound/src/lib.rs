//! The sound system (spec: `tsc-spec/specs/sound.md`): samples, sound control files, the
//! controller-driven runtime that decides what plays, and a software mixer.

mod curve;
mod dav;
mod efx;
mod mixer;
mod output;
mod proxy;
mod runtime;

pub use curve::Curve;
pub use dav::{Sample, SampleError, decode};
pub use efx::{EaxReverb, LowPass, Occlusion, Reverb};
pub use output::{Player, write_wav};
pub use proxy::{
    Ambient, Chain, Condition, Group, GroupAction, Loop, Modifier, ModifierKind, Oneshot,
    PlayState, ProxyControl, ProxyError, Revision, Sound, SoundKind, Trigger,
};
pub use runtime::{
    Config, InstanceId, Listener, ProxyId, SampleSource, SoundSystem, SourceState, Stats,
    component_due,
};
