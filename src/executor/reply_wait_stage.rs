#[repr(u8)]
pub(super) enum ReplyWaitStage {
    Waiting,
    Detached,
    Claimed,
}
