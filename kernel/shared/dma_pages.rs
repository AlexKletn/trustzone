// SPDX-License-Identifier: GPL-2.0
//! Verification of the physical address of each DMA area page.

pub(crate) fn matches<F>(base: usize, size: usize, dma: u64, page_size: usize, mut physical: F) -> bool
where
    F: FnMut(usize) -> Option<u64>,
{
    if !page_size.is_power_of_two() || base == 0 || base % page_size != 0 || size == 0 || size % page_size != 0
        || dma == 0 || dma % page_size as u64 != 0 || base.checked_add(size).is_none()
        || dma.checked_add(size as u64).is_none()
    {
        return false;
    }
    (0..size).step_by(page_size).all(|offset| {
        physical(base + offset) == Some(dma + offset as u64)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_every_page_and_rejects_invalid_ranges() {
        assert!(matches(0x1000, 0x2000, 0x3000, 4096, |v| Some(v as u64 + 0x2000)));
        assert!(!matches(0x1000, 0x2000, 0x3000, 4096, |v| if v == 0x2000 { None } else { Some(0x3000) }));
        assert!(!matches(0x1000, 0x2000, 0x3000, 4096, |_| Some(0x3000)));
        assert!(!matches(0x1001, 0x1000, 0x3000, 4096, |_| Some(0x3000)));
        assert!(!matches(0x1000, 0x1001, 0x3000, 4096, |_| Some(0x3000)));
        assert!(!matches(0x1000, 0x1000, u64::MAX - 4095, 4096, |_| Some(0)));
        assert!(matches(0x10000, 0x20000, 0x30000, 65536, |v| Some(v as u64 + 0x20000)));
        assert!(!matches(0x10000, 0x20000, 0x30000, 0, |_| Some(0)));
    }
}
