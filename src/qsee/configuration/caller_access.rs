pub(crate) struct CallerAccess(bool);

impl CallerAccess {
    #[cfg(not(test))]
    pub(crate) fn current() -> Self {
        // SAFETY: Capable checks the current task's capability in init_user_ns.
        Self(unsafe { kernel::bindings::capable(kernel::bindings::CAP_SYS_ADMIN as i32) })
    }

    #[cfg(test)]
    pub(crate) fn for_test(privileged: bool) -> Self {
        Self(privileged)
    }

    pub(super) fn allows_qsee(&self) -> bool {
        self.0
    }
}
