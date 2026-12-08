pub enum DispatchError<A, F, R, B> {
    Admission { source: A, buffers: B },
    Completion { source: F, result: R, buffers: B },
}

impl<A, F, R, B> core::fmt::Debug for DispatchError<A, F, R, B> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::Admission { .. } => "Admission(..)",
            Self::Completion { .. } => "Completion(..)",
        })
    }
}
