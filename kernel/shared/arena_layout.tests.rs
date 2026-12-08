use super::ArenaLayout;

#[test]
fn sizes_are_independent_and_checked() {
    let layout = ArenaLayout { request: 128, response: 64, body: 1024 * 1024 };
    assert_eq!(layout.pool_size(4096), Some(1024 * 1024 + 8192));
    assert_eq!(ArenaLayout { request: 8193, response: 5, body: 1 }.pool_size(4096), Some(20480));
    assert_eq!(ArenaLayout { body: 0, ..layout }.pool_size(4096), None);
    assert_eq!(ArenaLayout { body: usize::MAX, ..layout }.pool_size(4096), None);
    assert_eq!(layout.pool_size(0), None);
    assert_eq!(layout.pool_size(3000), None);
}
