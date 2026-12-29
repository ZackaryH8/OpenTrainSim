//! Tells whether the program has nearly all of the GPU's memory that it can have.

use std::pin::pin;
use std::task::{Context, Poll, Waker};

/// Per cent of what the system lets the program have, which is less when others use the GPU.
const FULL: u8 = 85;
/// Bytes asked for to find out. Some drivers count all the program has, and refuse even a little
/// once that is [`FULL`]. Others count each way to the GPU by itself, against what is still free:
/// they refuse this much when less is left.
const PROBE: u64 = 128 << 20;

/// A second way to the GPU that nothing is drawn with, and that refuses what would make it full.
/// The way that is drawn with must not have such a limit: when it cannot even make the buffers that
/// it copies through, all it has is lost.
pub struct Gauge {
    device: wgpu::Device,
}

impl Gauge {
    /// For the GPU of `device`. `None` if it cannot be opened again.
    pub fn new(device: &wgpu::Device) -> Option<Self> {
        let info = device.adapter_info();
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        descriptor.backends = info.backend.into();
        descriptor.memory_budget_thresholds.for_resource_creation = Some(FULL);
        let instance = wgpu::Instance::new(descriptor);
        let adapters = pollster::block_on(instance.enumerate_adapters(info.backend.into()));
        let same = |adapter: &wgpu::Adapter| {
            let other = adapter.get_info();
            (other.vendor, other.device, &other.name) == (info.vendor, info.device, &info.name)
        };
        let adapter = adapters.into_iter().find(same)?;
        let (device, _) = pollster::block_on(adapter.request_device(&Default::default())).ok()?;
        Some(Self { device })
    }

    /// Always false where the system does not tell.
    pub fn is_full(&self) -> bool {
        let scope = self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let probe = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("gauge"),
            size: PROBE,
            usage: wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let error = pin!(scope.pop()).poll(&mut Context::from_waker(Waker::noop()));
        // Gives it back at once.
        probe.destroy();
        self.device.poll(wgpu::PollType::Poll).ok();
        matches!(error, Poll::Ready(Some(_)))
    }
}
