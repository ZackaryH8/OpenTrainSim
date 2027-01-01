//! Vulkan: `VK_EXT_memory_budget`.

use ash::{ext, vk};
use wgpu::hal::api::Vulkan;

use crate::Reading;

pub(crate) fn read(device: &wgpu::Device) -> Option<Reading> {
    // SAFETY: the device is only asked about, and neither destroyed nor kept.
    let device = unsafe { device.as_hal::<Vulkan>() }?;
    let extensions = device.enabled_device_extensions();
    // wgpu turns it on wherever there is one.
    if !extensions.contains(&ext::memory_budget::NAME) {
        return None;
    }
    let instance = device.shared_instance();
    // The call came with this version. Before it, it is an extension's.
    if instance.instance_api_version() < vk::API_VERSION_1_1 {
        return None;
    }
    let mut budgets = vk::PhysicalDeviceMemoryBudgetPropertiesEXT::default();
    let mut properties = vk::PhysicalDeviceMemoryProperties2::default().push_next(&mut budgets);
    // SAFETY: the physical device is of this instance, which `device` keeps alive, the instance has
    // the call by its version, and the GPU has the extension of the structure chained on.
    unsafe {
        instance
            .raw_instance()
            .get_physical_device_memory_properties2(device.raw_physical_device(), &mut properties);
    }
    let memory = properties.memory_properties;
    // The GPU's own. A smaller one beside it is only the part that the processor can reach.
    let own = memory
        .memory_heaps_as_slice()
        .iter()
        .enumerate()
        .filter(|(_, heap)| heap.flags.contains(vk::MemoryHeapFlags::DEVICE_LOCAL))
        .max_by_key(|(_, heap)| heap.size)?
        .0;
    Some(Reading {
        used: budgets.heap_usage[own],
        budget: budgets.heap_budget[own],
    })
}
