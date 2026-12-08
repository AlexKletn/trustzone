use core::sync::atomic::{AtomicU8, Ordering::Relaxed};
use super::reply_wait_stage::ReplyWaitStage as Stage;

pub(crate) struct ReplyWait(AtomicU8);

impl ReplyWait {
    pub(crate) const fn new() -> Self {
        Self(AtomicU8::new(Stage::Waiting as u8))
    }

    pub(crate) fn detach(&self) -> bool {
        self.advance(Stage::Detached)
    }

    pub(crate) fn deliver<R, D>(&self, reply: R, deliver: impl FnOnce(R) -> D) -> Result<D, R> {
        if !self.advance(Stage::Claimed) {
            return Err(reply);
        }
        Ok(deliver(reply))
    }

    fn advance(&self, next: Stage) -> bool {
        self.0.compare_exchange(Stage::Waiting as u8, next as u8, Relaxed, Relaxed).is_ok()
    }
}
