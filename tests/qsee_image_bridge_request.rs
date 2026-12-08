#[path = "../src/qsee/image_bridge_request.rs"]
mod image_bridge_request;
#[path = "../src/qsee/pool_region.rs"]
mod pool_region;

use image_bridge_request::ImageBridgeRequest;
use pool_region::PoolRegion;

#[test]
fn encodes_full_pool_without_overlapping_protocol_flags() {
    let region = PoolRegion::from_inclusive(0xfe80_0000, 0xffbf_ffff, 4096).unwrap();
    let request = ImageBridgeRequest::new(region, region.start(), region.length()).unwrap();
    assert_eq!(request.non_secure, 0xfe80_0006);
    assert_eq!(request.secure, 0xfe80_0006);
    assert_eq!(request.size_and_vm_count, 0x140_0200);
    assert_eq!(request.vmid, 3);
}

#[test]
fn refuses_partial_shifted_or_out_of_range_mappings() {
    let region = PoolRegion::from_inclusive(0x4000, 0x5fff, 4096).unwrap();
    assert!(ImageBridgeRequest::new(region, 0x4000, 0x1000).is_none());
    assert!(ImageBridgeRequest::new(region, 0x5000, 0x2000).is_none());
    let high = PoolRegion::from_inclusive(0xffff_f000, 0x1_0000_0fff, 4096).unwrap();
    assert!(ImageBridgeRequest::new(high, high.start(), high.length()).is_none());
}
