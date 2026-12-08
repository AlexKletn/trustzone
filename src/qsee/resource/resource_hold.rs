/// # Safety
/// The value exclusively owns its pages, mappings, bridges, device binding, and module pin.
/// Leaking it preserves those guarantees, including during an attempted device unbind. The
/// resource has not been exposed to TZ when ownership is transferred and may be released
/// before registration. External code neither releases nor modifies the resource independently
/// of this value. Moving it preserves the DMA addresses.
pub(crate) unsafe trait ResourceHold: 'static {}
