use super::Authority;
use core::mem::ManuallyDrop;

pub(super) struct FenceOnDrop<'a, A: Authority> {
    authority: &'a A,
    ticket: Option<ManuallyDrop<A::Ticket>>,
}

impl<'a, A: Authority> FenceOnDrop<'a, A> {
    pub(super) fn new(authority: &'a A, ticket: A::Ticket) -> Self {
        Self {
            authority,
            ticket: Some(ManuallyDrop::new(ticket)),
        }
    }

    pub(super) fn ticket(&self) -> &A::Ticket {
        self.ticket.as_ref().expect("билет удерживается")
    }

    pub(super) fn take(&mut self) -> ManuallyDrop<A::Ticket> {
        self.ticket.take().expect("билет удерживается")
    }
}

impl<A: Authority> Drop for FenceOnDrop<'_, A> {
    fn drop(&mut self) {
        if let Some(ticket) = self.ticket.as_ref() {
            let _ = self.authority.uncertain(ticket);
        }
    }
}
