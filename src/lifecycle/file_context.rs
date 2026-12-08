use super::{Application, Error, Registry, Session};
#[cfg(test)]
use super::Call;

pub(crate) struct FileContext<'a> {
    session: Option<Session<'a>>,
}

impl<'a> FileContext<'a> {
    pub(crate) const fn new() -> Self {
        Self { session: None }
    }

    #[cfg(test)]
    pub(crate) fn session(&self) -> Option<&Session<'a>> {
        self.session.as_ref()
    }

    /// # Safety
    /// File authority on a particular application is verified and cannot be revoked until the
    /// binding is complete; access to the registry is serialized.
    pub(crate) unsafe fn bind<const APPLICATIONS: usize, const CONTEXTS: usize>(
        &mut self,
        registry: &mut Registry<'a, APPLICATIONS, CONTEXTS>,
        application: &Application<'a>,
    ) -> Result<(), Error> {
        if self.session.is_some() {
            return Err(Error::AlreadyBoundFile);
        }
        let session = registry.open(application)?;
        let result = unsafe { registry.authorize(&session) };
        self.session = Some(session);
        if let Err(error) = result {
            self.close(registry)?;
            return Err(error);
        }
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn admit<const APPLICATIONS: usize, const CONTEXTS: usize>(
        &self,
        registry: &mut Registry<'a, APPLICATIONS, CONTEXTS>,
    ) -> Result<Call<'a>, Error> {
        registry.admit(self.session.as_ref().ok_or(Error::UnboundFile)?)
    }

    pub(crate) fn admit_pinned<P: super::ModuleLease, const APPLICATIONS: usize, const CONTEXTS: usize>(
        &self,
        registry: &mut Registry<'a, APPLICATIONS, CONTEXTS>,
        pin: P,
    ) -> Result<super::PinnedCall<'a, P>, Error> {
        registry.admit_pinned(self.session.as_ref().ok_or(Error::UnboundFile)?, pin)
    }

    pub(crate) fn close<const APPLICATIONS: usize, const CONTEXTS: usize>(
        &mut self,
        registry: &mut Registry<'a, APPLICATIONS, CONTEXTS>,
    ) -> Result<(), Error> {
        let Some(session) = self.session.take() else { return Ok(()) };
        match registry.close(session) {
            Ok(()) => Ok(()),
            Err((error, session)) => {
                self.session = Some(session);
                Err(error)
            }
        }
    }
}
