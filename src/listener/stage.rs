// SPDX-License-Identifier: GPL-2.0
//! Stages of a single request to the daemon. The endpoint owns the external lock.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    Idle,
    Waiting { id: u32 },
    Answered { status: i32 },
    Poisoned,
}

impl Stage {
    pub(crate) fn begin(&mut self, id: u32) -> bool {
        if *self != Self::Idle { return false; }
        *self = Self::Waiting { id };
        true
    }

    pub(crate) fn answer(&mut self, status: i32) -> bool {
        if !matches!(self, Self::Waiting { .. }) { return false; }
        *self = Self::Answered { status };
        true
    }

    pub(crate) fn abort(&mut self) {
        if matches!(self, Self::Waiting { .. }) { *self = Self::Poisoned; }
    }

    pub(crate) fn consume(&mut self) -> Option<i32> {
        if let Self::Answered { status } = *self {
            *self = Self::Idle;
            Some(status)
        } else { None }
    }
}

#[cfg(test)]
#[path = "stage.tests.rs"]
mod tests;
