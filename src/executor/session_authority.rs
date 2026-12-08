use crate::{core::Binding, dispatch::Authority, lifecycle::{Error, PinnedCall, Session}};
use super::{AdmissionError, LeaseSource, QseeAuthority, RegistryLock};

pub(crate) struct SessionAuthority<'b, 'a, L, S, const APPLICATIONS: usize, const CONTEXTS: usize> {
    book: &'b L,
    session: &'b Session<'a>,
    leases: &'b S,
}

impl<'b, 'a, L, S, const APPLICATIONS: usize, const CONTEXTS: usize> SessionAuthority<'b, 'a, L, S, APPLICATIONS, CONTEXTS> {
    pub(crate) fn new(book: &'b L, session: &'b Session<'a>, leases: &'b S) -> Self {
        Self { book, session, leases }
    }
}

impl<'a, L, S, const APPLICATIONS: usize, const CONTEXTS: usize> Authority for SessionAuthority<'_, 'a, L, S, APPLICATIONS, CONTEXTS>
where
    L: RegistryLock<'a, APPLICATIONS, CONTEXTS>,
    S: LeaseSource,
{
    type Ticket = PinnedCall<'a, S::Lease>;
    type Binding = Binding<'a>;
    type AdmissionError = AdmissionError;
    type FinishError = (Error, Self::Ticket);
    type FenceError = Error;

    fn admit(&self) -> Result<Self::Ticket, Self::AdmissionError> {
        let pin = self.leases.acquire().ok_or(AdmissionError::LeaseUnavailable)?;
        self.book.with_registry(|book| book.admit_pinned(self.session, pin)).map_err(AdmissionError::Lifecycle)
    }
    fn binding(&self, ticket: &Self::Ticket) -> Self::Binding { ticket.binding() }
    fn uncertain(&self, ticket: &Self::Ticket) -> Result<(), Self::FenceError> {
        self.book.with_registry(|book| book.fence_pinned(ticket))
    }
    unsafe fn finish(&self, ticket: Self::Ticket) -> Result<(), Self::FinishError> {
        self.book.with_registry(|book| unsafe { book.finish_pinned(ticket) })
    }
}

unsafe impl<'a, L, S, const APPLICATIONS: usize, const CONTEXTS: usize> QseeAuthority for SessionAuthority<'_, 'a, L, S, APPLICATIONS, CONTEXTS>
where
    L: RegistryLock<'a, APPLICATIONS, CONTEXTS>,
    S: LeaseSource,
{}
