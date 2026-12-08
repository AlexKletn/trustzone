use core::num::NonZeroU32;

pub(crate) struct AddressPatch {
    offset: usize,
    address: NonZeroU32,
}

impl AddressPatch {
    pub(crate) fn new(offset: usize, address: u64) -> Option<Self> {
        let address = NonZeroU32::new(u32::try_from(address).ok()?)?;
        Some(Self { offset, address })
    }

    pub(crate) fn apply_all(patches: &[Self], request: &mut [u8]) -> bool {
        if !Self::valid_offsets(patches.iter().map(|patch| patch.offset), request.len()) {
            return false;
        }
        for patch in patches {
            request[patch.offset..patch.offset + size_of::<u32>()]
                .copy_from_slice(&patch.address.get().to_le_bytes());
        }
        true
    }

    pub(crate) fn valid_offsets(offsets: impl Iterator<Item = usize> + Clone, length: usize) -> bool {
        let width = size_of::<u32>();
        offsets.clone().enumerate().all(|(index, offset)| {
            offset.checked_add(width).is_some_and(|end| end <= length)
                && offsets.clone().take(index).all(|previous| previous.abs_diff(offset) >= width)
        })
    }
}

#[cfg(test)]
#[path = "address_patch.tests.rs"]
mod tests;
