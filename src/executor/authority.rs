use crate::dispatch::Authority;

/// # Safety
/// Each issued ticket secures the module and the admission book to the confirmed stop. The
/// fence prevents re-access to the same resources. The completion error saves the ticket and
/// its link to the module in the returned error.
pub(crate) unsafe trait QseeAuthority: Authority {}
