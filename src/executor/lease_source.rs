use crate::lifecycle::ModuleLease;

pub(crate) trait LeaseSource {
    type Lease: ModuleLease;
    fn acquire(&self) -> Option<Self::Lease>;
}
