use core::mem::ManuallyDrop;
use crate::{dispatch::RetainedBuffers, lifecycle::ModuleLease};
use super::{LoadBook, LoadTicket};

#[must_use]
pub(crate) struct LoadReleased<'b, 'a, B: RetainedBuffers, P: ModuleLease, const CAPACITY: usize> {
    book: &'b mut LoadBook<'a, CAPACITY>,
    index: usize,
    serial: u64,
    image: ManuallyDrop<B>,
    pin: ManuallyDrop<P>,
}

impl<'b, 'a, B: RetainedBuffers, P: ModuleLease, const CAPACITY: usize> LoadReleased<'b, 'a, B, P, CAPACITY> {
    pub(super) fn new(book: &'b mut LoadBook<'a, CAPACITY>, ticket: LoadTicket<'a, B, P>) -> Self {
        Self { book, index: ticket.index, serial: ticket.serial, image: ticket.image, pin: ticket.pin }
    }
}

impl<B: RetainedBuffers, P: ModuleLease, const CAPACITY: usize> core::fmt::Debug for LoadReleased<'_, '_, B, P, CAPACITY> {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("LoadReleased(..)")
    }
}

impl<B: RetainedBuffers, P: ModuleLease, const CAPACITY: usize> Drop for LoadReleased<'_, '_, B, P, CAPACITY> {
    fn drop(&mut self) {
        unsafe { ManuallyDrop::drop(&mut self.image) };
        self.book.finish_cleanup(self.index, self.serial);
        unsafe { ManuallyDrop::drop(&mut self.pin) };
    }
}
