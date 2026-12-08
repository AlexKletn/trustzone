use crate::dispatch::{self, DispatchError, Invocation, Outcome, RetainedBuffers};
use super::{Backend, Listener, QseeAuthority, TransportResult};

/// # Safety
/// Port implementations, the common owner of hardware resources, and synchronization are
/// consistent with their contracts for the full duration of TA access. The loading of a
/// permanent TA further retains the image and module after the return: the completion of the
/// boot call does not in itself provide this.
pub(crate) unsafe fn execute<A, B, T, L>(
    authority: &A,
    resources: B,
    backend: &T,
    listener: &L,
) -> Result<
    Outcome<Result<T::Reply, T::Error>, B, A::Ticket, A::FenceError>,
    DispatchError<A::AdmissionError, A::FinishError, Result<T::Reply, T::Error>, B>,
>
where
    A: QseeAuthority,
    B: RetainedBuffers,
    L: Listener,
    T: Backend<B, L, Binding = A::Binding>,
{
    unsafe {
        dispatch::dispatch(authority, resources, |binding, resources| {
            match backend.execute(binding, resources, listener) {
                TransportResult::NotSubmitted(error) => Invocation::Completed(Err(error)),
                TransportResult::Completed(reply) => Invocation::Completed(Ok(reply)),
                TransportResult::Unknown(error) => Invocation::Unknown(Err(error)),
            }
        })
    }
}
