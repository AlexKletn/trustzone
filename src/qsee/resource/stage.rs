#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Stage {
    Prepared,
    Registering,
    Bridged,
    Draining,
    Deleting,
    Released,
    Fenced,
}
