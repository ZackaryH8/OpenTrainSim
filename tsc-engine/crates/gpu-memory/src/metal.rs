//! Metal: what the device recommends at most.

use objc2::runtime::NSObjectProtocol;
use objc2::sel;
use objc2_metal::MTLDevice;
use wgpu::hal::api::Metal;

use crate::Reading;

pub(crate) fn read(device: &wgpu::Device) -> Option<Reading> {
    // SAFETY: the device is only asked about, and neither destroyed nor kept.
    let device = unsafe { device.as_hal::<Metal>() }?;
    let device = device.raw_device();
    // It came with macOS 10.13, and the program runs on 10.12.
    if !device.respondsToSelector(sel!(currentAllocatedSize)) {
        return None;
    }
    Some(Reading {
        used: device.currentAllocatedSize() as u64,
        budget: device.recommendedMaxWorkingSetSize(),
    })
}
