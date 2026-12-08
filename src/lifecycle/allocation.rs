use core::ptr::addr_of_mut;
use super::{Error, Slot};
use crate::{core::OwnerKey, sessions::Sessions};

#[cfg(test)]
pub(super) type SlotBox<'a, const CONTEXTS: usize> = std::boxed::Box<Slot<'a, CONTEXTS>>;
#[cfg(not(test))]
pub(super) type SlotBox<'a, const CONTEXTS: usize> = kernel::alloc::KVBox<Slot<'a, CONTEXTS>>;

pub(super) fn allocate_slot<'a, const CONTEXTS: usize>(key: &'a OwnerKey) -> Result<SlotBox<'a, CONTEXTS>, Error> {
    #[cfg(test)]
    let mut allocation = std::boxed::Box::<Slot<'a, CONTEXTS>>::new_uninit();
    #[cfg(not(test))]
    let mut allocation = kernel::alloc::KVBox::<Slot<'a, CONTEXTS>>::new_uninit(kernel::alloc::flags::GFP_KERNEL)
        .map_err(|_| Error::Allocation)?;

    let target = allocation.as_mut_ptr();
    unsafe {
        Sessions::<CONTEXTS>::initialize_at(addr_of_mut!((*target).sessions).cast(), key).map_err(Error::Session)?;
        addr_of_mut!((*target).identity).write(None);
        addr_of_mut!((*target).generation).write(0);
        Ok(allocation.assume_init())
    }
}
