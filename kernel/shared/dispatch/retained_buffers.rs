/// # Safety
/// The facility owns all areas, DMA maps, bridges and call pools. Their addresses and
/// lifetimes are independent of the object’s movement; clones, links, and external owners
/// cannot release or reuse the memory until the TA has been confirmed to cease access. The
/// external mutation does not violate the rules of aliasing Rust: the CPU and TA are
/// synchronized, the coordination of the cache and DMA is carried out in the desired
/// direction. A value leak retains these warranties, including the case of an unknown call
/// result.
pub unsafe trait RetainedBuffers: 'static {}
