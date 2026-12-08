use core::pin::Pin;
use kernel::{alloc::KBox, prelude::*, sync::Mutex};

use crate::{
    core::OwnerKey,
    lifecycle::{Error as LifecycleError, Registry},
};

const APPLICATIONS: usize = 16;
static OWNERS: [OwnerKey; APPLICATIONS] = [const { OwnerKey::new() }; APPLICATIONS];

pub(super) type SessionRegistry = Registry<'static, APPLICATIONS, 1>;

pub(super) fn allocate() -> Result<Pin<KBox<Mutex<SessionRegistry>>>> {
    KBox::pin_init(kernel::new_mutex!(Registry::new(&OWNERS)), GFP_KERNEL)
}

pub(super) fn errno(error: LifecycleError) -> Error {
    match error {
        LifecycleError::Allocation => ENOMEM,
        LifecycleError::Capacity | LifecycleError::DuplicateApplication => EBUSY,
        LifecycleError::GenerationExhausted => EOVERFLOW,
        _ => EIO,
    }
}
