use kernel::prelude::*;

#[derive(Clone, Copy)]
pub(crate) enum DiagnosticMode {
    Disabled,
    Prepare,
    Bridge,
    Application,
    Session,
}

impl DiagnosticMode {
    pub(crate) const fn supports_session_lifecycle() -> bool {
        cfg!(CONFIG_QCOM_SCM) && !cfg!(CONFIG_OF_OVERLAY) && !cfg!(CONFIG_MODULE_FORCE_UNLOAD)
    }

    pub(crate) fn select(value: u32) -> Result<Self> {
        match value {
            0 => Ok(Self::Disabled),
            1 => Ok(Self::Prepare),
            2 if Self::supports_session_lifecycle() => Ok(Self::Bridge),
            3 if Self::supports_session_lifecycle() => Ok(Self::Application),
            4 if Self::supports_session_lifecycle() => Ok(Self::Session),
            2..=4 => Err(ENOTSUPP),
            _ => Err(EINVAL),
        }
    }
}
