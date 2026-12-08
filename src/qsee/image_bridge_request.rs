use super::pool_region::PoolRegion;

const READ_WRITE: u64 = 0x6;
const ONE_VM: u64 = 1 << 9;
const HLOS_VMID: u64 = 3;
const BRIDGE_ALIGNMENT: u64 = 4096;

#[derive(Debug, Eq, PartialEq)]
pub(super) struct ImageBridgeRequest {
    pub(super) non_secure: u64,
    pub(super) secure: u64,
    pub(super) size_and_vm_count: u64,
    pub(super) vmid: u64,
}

impl ImageBridgeRequest {
    pub(super) fn new(region: PoolRegion, address: u64, span: u64) -> Option<Self> {
        if !region.is_full_span(address, span)
            || !region.accepts_image(address, span, BRIDGE_ALIGNMENT, u64::from(u32::MAX))
            || span % BRIDGE_ALIGNMENT != 0
        {
            return None;
        }
        Some(Self {
            non_secure: address | READ_WRITE,
            secure: address | READ_WRITE,
            size_and_vm_count: span | ONE_VM,
            vmid: HLOS_VMID,
        })
    }
}
