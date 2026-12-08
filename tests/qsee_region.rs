#[path = "../src/qsee/pool_region.rs"]
mod pool_region;

use pool_region::PoolRegion;

#[test]
fn image_must_fit_both_the_pool_and_the_transport_address_window() {
    let pool = PoolRegion::from_inclusive(0xffe0_0000, 0x1_001f_ffff, 4096).unwrap();
    let last_address = u64::from(u32::MAX);
    assert!(pool.accepts_image(0xfff0_0000, 0x10_0000, 4096, last_address));
    assert!(!pool.accepts_image(0xfff0_0000, 0x10_0001, 4096, last_address));
    assert!(!pool.accepts_image(0xffd0_0000, 4096, 4096, last_address));
    assert!(!pool.accepts_image(0xfff0_0001, 4096, 4096, last_address));
    assert!(!pool.accepts_image(0xfff0_0000, u64::MAX, 4096, last_address));
    assert!(!pool.accepts_image(0xfff0_0000, 0, 4096, last_address));
}

#[test]
fn reserved_region_requires_nonempty_aligned_nonoverflowing_range() {
    assert!(PoolRegion::from_inclusive(0x1000, 0x2fff, 4096).is_some());
    assert!(PoolRegion::from_inclusive(0x1001, 0x2fff, 4096).is_none());
    assert!(PoolRegion::from_inclusive(0x1000, 0x2ffe, 4096).is_none());
    assert!(PoolRegion::from_inclusive(0x3000, 0x2fff, 4096).is_none());
    assert!(PoolRegion::from_inclusive(0x1000, u64::MAX, 4096).is_none());
    assert!(PoolRegion::from_inclusive(0x1000, 0x1fff, 0).is_none());
}

#[test]
fn reserved_region_does_not_fix_page_size_to_the_tablet() {
    assert!(PoolRegion::from_inclusive(0x10000, 0x2ffff, 65536).is_some());
    assert!(PoolRegion::from_inclusive(0x1000, 0x2fff, 65536).is_none());
}
