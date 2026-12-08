use super::Binding;

/// It's the only call we've ever made. Losing a ticket leaves the meter busy. It's the only
/// call we've ever made. Losing a ticket leaves the meter busy. The ticket cannot be copied:
/// one call can only be completed once.
#[must_use]
#[derive(Debug)]
pub struct Call<'a> {
    pub(super) binding: Binding<'a>,
}

impl<'a> Call<'a> {
    /// The route is fixed at admission and does not depend on the current device ID.
    pub fn binding(&self) -> Binding<'a> {
        self.binding
    }
}
