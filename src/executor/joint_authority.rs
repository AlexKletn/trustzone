use crate::{core::Binding, dispatch::Authority, lifecycle::Session, qsee::resource};
use super::{JointAdmissionError, JointFenceError, JointFinishError, JointState, JointTicket, LeaseSource, QseeAuthority};

pub(crate) struct JointAuthority<'b, 'a, L, S, const APPLICATIONS: usize, const CONTEXTS: usize> {
    state: &'b L,
    session: &'b Session<'a>,
    leases: &'b S,
}

impl<'b, 'a, L, S, const APPLICATIONS: usize, const CONTEXTS: usize> JointAuthority<'b, 'a, L, S, APPLICATIONS, CONTEXTS> {
    pub(crate) fn new(state: &'b L, session: &'b Session<'a>, leases: &'b S) -> Self {
        Self { state, session, leases }
    }
}

impl<'a, L, S, const APPLICATIONS: usize, const CONTEXTS: usize> Authority for JointAuthority<'_, 'a, L, S, APPLICATIONS, CONTEXTS>
where
    L: JointState<'a, APPLICATIONS, CONTEXTS>,
    S: LeaseSource,
{
    type Ticket = JointTicket<'a, S::Lease>;
    type Binding = Binding<'a>;
    type AdmissionError = JointAdmissionError<'a, S::Lease>;
    type FinishError = (JointFinishError, Self::Ticket);
    type FenceError = JointFenceError;

    fn admit(&self) -> Result<Self::Ticket, Self::AdmissionError> {
        let pin = self.leases.acquire().ok_or(JointAdmissionError::LeaseUnavailable)?;
        self.state.with_state(|book, resource| {
            let application = book.admit_pinned(self.session, pin).map_err(JointAdmissionError::Application)?;
            match resource.admit() {
                Ok(call) => Ok(JointTicket { application, resource: Some(call) }),
                Err(error) => match unsafe { book.finish_pinned(application) } {
                    Ok(()) => Err(JointAdmissionError::Resource(error)),
                    Err((cause, pinned)) => Err(JointAdmissionError::Rollback { resource: error, application: cause, pinned }),
                },
            }
        })
    }

    fn binding(&self, ticket: &Self::Ticket) -> Self::Binding { ticket.application.binding() }

    fn uncertain(&self, ticket: &Self::Ticket) -> Result<(), Self::FenceError> {
        self.state.with_state(|book, resource| {
            let resource_error = if resource.stage() == resource::Stage::Fenced { None } else { resource.mark_uncertain().err() };
            let application_error = book.fence_pinned(&ticket.application).err();
            if resource_error.is_none() && application_error.is_none() { Ok(()) }
            else { Err(JointFenceError { application: application_error, resource: resource_error }) }
        })
    }

    unsafe fn finish(&self, mut ticket: Self::Ticket) -> Result<(), Self::FinishError> {
        self.state.with_state(|book, resource| {
            let Some(call) = ticket.resource.take() else { return Err((JointFinishError::MissingResource, ticket)); };
            if let Err((error, call)) = unsafe { resource.finish(call) } {
                ticket.resource = Some(call);
                return Err((JointFinishError::Resource(error), ticket));
            }
            match unsafe { book.finish_pinned(ticket.application) } {
                Ok(()) => Ok(()),
                Err((error, application)) => Err((JointFinishError::Application(error), JointTicket { application, resource: None })),
            }
        })
    }
}

unsafe impl<'a, L, S, const APPLICATIONS: usize, const CONTEXTS: usize> QseeAuthority for JointAuthority<'_, 'a, L, S, APPLICATIONS, CONTEXTS>
where
    L: JointState<'a, APPLICATIONS, CONTEXTS>,
    S: LeaseSource,
{}
