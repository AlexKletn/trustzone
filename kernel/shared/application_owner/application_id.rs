use core::num::NonZeroU32;

/// An identifier issued by a trusted environment.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ApplicationId(pub NonZeroU32);
