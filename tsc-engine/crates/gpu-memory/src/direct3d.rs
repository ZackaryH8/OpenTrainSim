//! Direct3D 12: the adapter's video memory info.

use wgpu::hal::api::Dx12;
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_QUERY_VIDEO_MEMORY_INFO,
    IDXGIAdapter3, IDXGIFactory4,
};

use crate::Reading;

pub(crate) type Adapter = IDXGIAdapter3;

/// The GPU of `device`. `None` if it is not drawn with by Direct3D.
pub(crate) fn adapter(device: &wgpu::Device) -> Option<Adapter> {
    // SAFETY: the device is only asked about, and neither destroyed nor kept.
    let device = unsafe { device.as_hal::<Dx12>() }?;
    // SAFETY: the device is alive, and the calls have no other conditions.
    unsafe {
        let id = device.raw_device().GetAdapterLuid();
        let factory: IDXGIFactory4 = CreateDXGIFactory1().ok()?;
        factory.EnumAdapterByLuid(id).ok()
    }
}

pub(crate) fn read(adapter: &Adapter) -> Option<Reading> {
    let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
    // SAFETY: `info` is valid to write to for the whole call. wgpu only uses the first node too.
    unsafe { adapter.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut info) }.ok()?;
    Some(Reading {
        used: info.CurrentUsage,
        budget: info.Budget,
    })
}
