pub trait Authority {
    type Ticket;
    type Binding;
    type AdmissionError;
    type FinishError;
    type FenceError;

    fn admit(&self) -> Result<Self::Ticket, Self::AdmissionError>;
    fn binding(&self, ticket: &Self::Ticket) -> Self::Binding;
    fn uncertain(&self, ticket: &Self::Ticket) -> Result<(), Self::FenceError>;

    /// # Safety
    /// All calls of the trusted environment to the call resources are completed.
    unsafe fn finish(&self, ticket: Self::Ticket) -> Result<(), Self::FinishError>;
}
