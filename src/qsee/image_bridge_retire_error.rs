use kernel::error::Error;

pub(super) enum ImageBridgeRetireError {
    Transport(Error),
    Secure(u64),
    Dma(Error),
}

impl core::fmt::Debug for ImageBridgeRetireError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Transport(error) => formatter.debug_tuple("Transport").field(error).finish(),
            Self::Secure(status) => formatter.debug_tuple("Secure").field(status).finish(),
            Self::Dma(error) => formatter.debug_tuple("Dma").field(error).finish(),
        }
    }
}
