use super::{
    admission_gate::AdmissionGate,
    scm_gate::ScmGate,
    session_registry::{self, SessionRegistry},
};
use crate::qsee::{DiagnosticMode, ImagePoolAttachment, QseeConfiguration};
use core::pin::Pin;
use kernel::{
    alloc::KBox,
    bindings,
    prelude::*,
    sync::{Arc, Mutex},
};

pub(super) struct DriverData {
    pub(super) configuration: QseeConfiguration,
    pub(super) gate: AdmissionGate,
    pub(super) attachment: Arc<ImagePoolAttachment>,
    pub(super) diagnostic: DiagnosticMode,
    pub(super) sessions: Pin<KBox<Mutex<SessionRegistry>>>,
    pub(super) scm_gate: Pin<KBox<Mutex<ScmGate>>>,
}

impl DriverData {
    pub(super) fn new(
        configuration: QseeConfiguration,
        attachment: Arc<ImagePoolAttachment>,
        diagnostic: DiagnosticMode,
    ) -> Result<Self> {
        Ok(Self {
            configuration,
            gate: AdmissionGate::new(),
            attachment,
            diagnostic,
            sessions: session_registry::allocate()?,
            scm_gate: KBox::pin_init(kernel::new_mutex!(ScmGate::Ready), GFP_KERNEL)?,
        })
    }

    /// # Safety
    /// TEE core keeps the device and driver data alive for the callback.
    pub(super) unsafe fn from_context<'a>(context: *mut bindings::tee_context) -> &'a Self {
        unsafe { &*bindings::tee_get_drvdata((*context).teedev).cast::<Self>() }
    }
}
