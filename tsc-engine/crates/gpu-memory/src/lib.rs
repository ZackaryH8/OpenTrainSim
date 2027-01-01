//! How much memory the system lets the program have on the GPU, and how much of it is taken.
//!
//! wgpu does not tell, so the driver is asked directly. That only reads numbers: nothing is put on
//! the GPU, and it does not wait for it. This is the one crate with unsafe code.

#[cfg(windows)]
mod direct3d;
#[cfg(target_vendor = "apple")]
mod metal;
#[cfg(not(target_vendor = "apple"))]
mod vulkan;

/// What the driver says, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reading {
    /// What the program has, with what the driver keeps for it.
    pub used: u64,
    /// The most it can have before things get slow or fail. Less when others use the GPU.
    pub budget: u64,
}

impl Reading {
    /// Whether nearly all of the budget is taken.
    pub fn is_nearly_full(self) -> bool {
        /// Per cent of the budget.
        const FULL: u64 = 85;
        /// Bytes that have to be left below that, for what is loaded before the next look.
        const SPARE: u64 = 128 << 20;
        self.used.saturating_add(SPARE) >= self.budget / 100 * FULL
    }
}

/// Reads the memory of one GPU.
pub struct Gauge {
    device: wgpu::Device,
    /// Finding it takes long, so it is kept.
    #[cfg(windows)]
    adapter: Option<direct3d::Adapter>,
}

impl Gauge {
    /// For the GPU of `device`.
    pub fn new(device: &wgpu::Device) -> Self {
        Self {
            #[cfg(windows)]
            adapter: direct3d::adapter(device),
            device: device.clone(),
        }
    }

    /// `None` where the driver does not tell.
    pub fn read(&self) -> Option<Reading> {
        #[cfg(windows)]
        if let Some(adapter) = &self.adapter {
            return direct3d::read(adapter);
        }
        #[cfg(target_vendor = "apple")]
        return metal::read(&self.device);
        #[cfg(not(target_vendor = "apple"))]
        return vulkan::read(&self.device);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1 << 20;

    fn is_nearly_full(used: u64, budget: u64) -> bool {
        let (used, budget) = (used * MB, budget * MB);
        Reading { used, budget }.is_nearly_full()
    }

    #[test]
    fn it_is_nearly_full_a_little_before_the_share() {
        assert!(!is_nearly_full(0, 8000));
        assert!(!is_nearly_full(6600, 8000));
        assert!(is_nearly_full(6700, 8000));
        assert!(is_nearly_full(9000, 8000));
    }

    #[test]
    fn with_no_budget_it_is_full() {
        assert!(is_nearly_full(0, 0));
        let most = Reading {
            used: u64::MAX,
            budget: u64::MAX,
        };
        assert!(most.is_nearly_full());
    }
}
