//! What is on the GPU: how much memory it takes, and what a frame draws.

use std::collections::HashMap;

/// The memory the program has on the GPU.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MemoryReport {
    /// Bytes that things on the GPU take.
    pub used: u64,
    /// Bytes taken from the GPU for them, in blocks that may be partly empty.
    pub reserved: u64,
    pub blocks: usize,
    /// What it is used for, with the number of things and their bytes, largest first.
    pub kinds: Vec<(String, usize, u64)>,
}

impl MemoryReport {
    /// `None` where the GPU's driver interface does not tell.
    pub(crate) fn of(device: &wgpu::Device) -> Option<Self> {
        let report = device.generate_allocator_report()?;
        let mut kinds: HashMap<String, (usize, u64)> = HashMap::new();
        for allocation in report.allocations {
            let (count, bytes) = kinds.entry(allocation.name).or_default();
            *count += 1;
            *bytes += allocation.size;
        }
        let kinds = kinds.into_iter();
        let mut kinds: Vec<_> = kinds
            .map(|(name, (count, size))| (name, count, size))
            .collect();
        kinds.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
        Some(Self {
            used: report.total_allocated_bytes,
            reserved: report.total_reserved_bytes,
            blocks: report.blocks.len(),
            kinds,
        })
    }
}

/// How much the last frame drew, apart from the ground and sky.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FrameCounts {
    pub calls: usize,
    pub copies: usize,
    pub triangles: usize,
}
