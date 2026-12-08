use std::sync::{Condvar, Mutex};
use super::{Lease, State};

pub(crate) struct Gate {
    state: Mutex<State>,
    drained: Condvar,
}

impl Gate {
    pub(crate) fn new() -> Self {
        Self { state: Mutex::new(State { accepting: true, active: 0 }), drained: Condvar::new() }
    }

    pub(crate) fn acquire(&self) -> Option<Lease<'_>> {
        let mut state = self.state.lock().unwrap();
        if !state.accepting { return None; }
        state.active = state.active.checked_add(1)?;
        Some(Lease(self))
    }

    pub(crate) fn close(&self) {
        self.state.lock().unwrap().accepting = false;
    }

    pub(crate) fn active(&self) -> usize {
        self.state.lock().unwrap().active
    }

    pub(crate) fn drained(&self) -> bool {
        self.active() == 0
    }

    pub(crate) fn wait(&self) {
        drop(self.drained.wait_while(self.state.lock().unwrap(), |state| state.active != 0).unwrap());
    }

    pub(super) fn release(&self) {
        self.state.lock().unwrap().active -= 1;
        self.drained.notify_all();
    }
}
