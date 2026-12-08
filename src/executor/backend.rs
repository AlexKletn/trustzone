use super::{Listener, TransportResult};
use crate::dispatch::RetainedBuffers;

/// # Safety
/// `NotSubmitted` is allowed only before the address is transferred to the trusted
/// environment, if they were not available to it from previous operations and can be returned.
/// `Completed` means confirmed resource shutdown and synchronization with the CPU. When a lost
/// response, continuation, or listener is lost, the adapter returns `Unknown`; there are few
/// SCM codes for confirmation.
pub(crate) unsafe trait Backend<B: RetainedBuffers, L: Listener> {
    type Binding;
    type Reply;
    type Error;

    fn execute(&self, binding: Self::Binding, resources: &B, listener: &L) -> TransportResult<Self::Reply, Self::Error>;
}
