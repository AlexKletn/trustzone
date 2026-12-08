use kernel::prelude::*;

pub(super) enum ScmGate {
    Ready,
    Fenced,
}

impl ScmGate {
    pub(super) fn admit(&self) -> Result {
        match self {
            Self::Ready => Ok(()),
            Self::Fenced => Err(EIO),
        }
    }

    pub(super) fn fence(&mut self) {
        *self = Self::Fenced;
    }
}
