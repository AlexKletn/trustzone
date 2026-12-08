use crate::{
    contract::{ApplicationCatalog, ApplicationId},
    lifecycle::{Application, FileContext, Registry},
    session_admission_error::SessionAdmissionError,
};

pub(crate) unsafe fn open<'owner, const APPLICATIONS: usize, const CONTEXTS: usize>(
    id: ApplicationId,
    catalog: &ApplicationCatalog<'_, Application<'owner>>,
    file: &mut FileContext<'owner>,
    registry: &mut Registry<'owner, APPLICATIONS, CONTEXTS>,
    permits: impl FnOnce(ApplicationId, &Application<'owner>) -> bool,
) -> Result<(), SessionAdmissionError> {
    let application = catalog.resolve(id).map_err(SessionAdmissionError::Catalog)?;
    if !permits(id, application) {
        return Err(SessionAdmissionError::AccessDenied);
    }
    // SAFETY: The calling synchronizes the verification of authority and reference with the
    // recall.
    unsafe { file.bind(registry, application) }.map_err(SessionAdmissionError::Lifecycle)
}
