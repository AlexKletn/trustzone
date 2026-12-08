/// # Safety
/// The value holds the reference to the executing code and the state of the module. A value
/// leak must retain this link until the confirmed TA stop.
pub(crate) unsafe trait ModuleLease: 'static {}
