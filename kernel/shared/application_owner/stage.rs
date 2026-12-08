/// The condition describes the admission, not the physical state of the TA.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stage {
    Unpublished,
    Available,
    Closing,
    Revoked,
    ReleaseUncertain,
}
