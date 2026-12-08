use kernel::{bindings, prelude::*};
use super::{pool_region::PoolRegion, region_node};

pub(crate) struct ImagePoolNode {
    region: PoolRegion,
}

impl ImagePoolNode {
    /// # Safety
    /// The device and its OF node are valid throughout the probe.
    pub(crate) unsafe fn inspect(device: *mut bindings::device) -> Result<Self> {
        let source = unsafe { (*device).of_node };
        let region = unsafe { region_node::inspect_node(source.cast()) }?;
        Ok(Self { region })
    }

    pub(crate) fn region(&self) -> PoolRegion {
        self.region
    }
}
