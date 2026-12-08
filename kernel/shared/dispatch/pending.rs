use core::mem::ManuallyDrop;

#[must_use]
pub struct Pending<R, B, T, E> {
    result: R,
    fence_error: Option<E>,
    _buffers: ManuallyDrop<B>,
    _ticket: ManuallyDrop<T>,
}

impl<R, B, T, E> Pending<R, B, T, E> {
    pub(super) fn new(
        result: R,
        fence_error: Option<E>,
        buffers: ManuallyDrop<B>,
        ticket: ManuallyDrop<T>,
    ) -> Self {
        Self {
            result,
            fence_error,
            _buffers: buffers,
            _ticket: ticket,
        }
    }
    pub fn result(&self) -> &R {
        &self.result
    }
    pub fn fence_error(&self) -> Option<E>
    where
        E: Copy,
    {
        self.fence_error
    }
    /// # Safety
    /// Resources and tickets remain withheld until a confirmed stop.
    pub unsafe fn into_parts(self) -> (R, Option<E>, ManuallyDrop<B>, ManuallyDrop<T>) {
        (self.result, self.fence_error, self._buffers, self._ticket)
    }
}
