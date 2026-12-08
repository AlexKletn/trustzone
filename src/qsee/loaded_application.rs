use kernel::prelude::*;

use super::{
    application_diagnostic, registered_image_bridge::RegisteredImageBridge,
    resource::ResourceHold, running_application::RunningApplication, ResidentName,
};

#[must_use]
pub(crate) struct LoadedApplication<R: ResourceHold> {
    name: ResidentName,
    application: RunningApplication,
    bridge: RegisteredImageBridge<R>,
}

impl<R: ResourceHold> LoadedApplication<R> {
    /// # Safety
    /// The session is authorized and calls are serialized. On error, the caller retains the
    /// command and fences the session.
    pub(crate) unsafe fn invoke(&self, command: &mut super::PreparedCommand) -> Result {
        unsafe { command.submit(self.application.id()) }
    }
    pub(crate) fn identity(&self) -> Result<(crate::core::ApplicationKind, crate::core::ApplicationId)> {
        let kind = crate::core::ApplicationKind::from_bytes(self.name.as_c_str().to_bytes())
            .map_err(|_| EINVAL)?;
        Ok((kind, self.application.identity()))
    }

    /// # Safety
    /// The caller has confirmed the TA is absent, excluded other loaders, and keeps SCM alive.
    /// The address and lengths describe the image in the supplied bridge.
    pub(super) unsafe fn start(
        mut bridge: RegisteredImageBridge<R>,
        name: &ResidentName,
        address: u64,
        lengths: crate::image::ImageLengths,
    ) -> Result<Self> {
        // SAFETY: This call owns the bridge, which remains pinned on error.
        match unsafe { application_diagnostic::start(name, address, lengths) } {
            Ok(application) => Ok(Self { name: *name, application, bridge }),
            Err(error) => {
                bridge.owner.owner().mark_uncertain().map_err(|_| EIO)?;
                Err(error)
            }
        }
    }

    /// # Safety
    /// TA calls are complete, new calls ruled out. SCM remains available.
    pub(super) unsafe fn stop(mut self) -> Result<RegisteredImageBridge<R>> {
        // SAFETY: The application belongs to this owner and no longer accepts commands.
        if let Err(error) = unsafe { application_diagnostic::stop(&self.name, &self.application) } {
            self.bridge.owner.owner().mark_uncertain().map_err(|_| EIO)?;
            return Err(error);
        }
        Ok(self.bridge)
    }
}
