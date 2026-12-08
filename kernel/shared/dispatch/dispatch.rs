use super::fence_on_drop::FenceOnDrop;
use super::{Authority, DispatchError, Invocation, Outcome, Pending, RetainedBuffers};
use core::mem::ManuallyDrop;

/// # Safety
/// The owner ensures the exclusivity, correct synchronization and preservation of the registry
/// and memory until all TA accesses have been confirmed complete.
pub unsafe fn dispatch<A, F, R, B>(
    authority: &A,
    buffers: B,
    invoke: F,
) -> Result<
    Outcome<R, B, A::Ticket, A::FenceError>,
    DispatchError<A::AdmissionError, A::FinishError, R, B>,
>
where
    A: Authority,
    B: RetainedBuffers,
    F: FnOnce(A::Binding, &B) -> Invocation<R>,
{
    let ticket = match authority.admit() {
        Ok(ticket) => ticket,
        Err(source) => return Err(DispatchError::Admission { source, buffers }),
    };
    let mut ticket = FenceOnDrop::new(authority, ticket);
    let buffers = ManuallyDrop::new(buffers);
    let binding = authority.binding(ticket.ticket());
    match invoke(binding, &buffers) {
        Invocation::Unknown(result) => {
            let fence_error = authority.uncertain(ticket.ticket()).err();
            Ok(Outcome::Unknown(Pending::new(
                result,
                fence_error,
                buffers,
                ticket.take(),
            )))
        }
        Invocation::Completed(result) => {
            let buffers = ManuallyDrop::into_inner(buffers);
            // SAFETY: The caller allows Completed only after confirming the stop.
            if let Err(source) =
                unsafe { authority.finish(ManuallyDrop::into_inner(ticket.take())) }
            {
                return Err(DispatchError::Completion {
                    source,
                    result,
                    buffers,
                });
            }
            Ok(Outcome::Completed { result, buffers })
        }
    }
}
