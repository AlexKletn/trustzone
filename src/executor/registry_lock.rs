use crate::lifecycle::Registry;

/// # Safety
/// All accesses to the resource use this registry under a general lock. The book, keys and
/// their addresses survive all admissions, including an unknown result. Resources of different
/// TAs do not physically intersect or are additionally guarded by an external owner in all
/// outcomes, including flow interruption.
pub(crate) unsafe trait RegistryLock<'a, const APPLICATIONS: usize, const CONTEXTS: usize> {
    fn with_registry<R>(&self, action: impl FnOnce(&mut Registry<'a, APPLICATIONS, CONTEXTS>) -> R) -> R;
}
