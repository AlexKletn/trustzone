use core::ptr::NonNull;
use kernel::{bindings, prelude::*};
use super::pool_region::PoolRegion;

unsafe extern "C" {
    fn cma_alloc(area: *mut bindings::cma, count: usize, align: u32, no_warn: bool)
        -> *mut bindings::page;
    fn cma_release(area: *mut bindings::cma, pages: *const bindings::page, count: usize)
        -> bool;
}

#[must_use]
pub(super) struct CmaImagePages {
    area: NonNull<bindings::cma>,
    page: NonNull<bindings::page>,
    count: usize,
}

impl CmaImagePages {
    pub(super) fn physical_address(&self) -> u64 {
        // SAFETY: The page is allocated and belongs to the object prior to release.
        unsafe { bindings::page_to_phys(self.page.as_ptr()) }
    }

    pub(super) fn first_page(&self) -> NonNull<bindings::page> {
        self.page
    }

    pub(super) fn span(&self) -> usize {
        self.count * bindings::PAGE_SIZE as usize
    }

    pub(super) fn copy_from(&mut self, source: &[u8]) -> Result {
        let page_size = bindings::PAGE_SIZE as usize;
        if source.len().div_ceil(page_size) > self.count {
            return Err(ERANGE);
        }
        for index in 0..self.count {
            let offset = index * page_size;
            let start = offset.min(source.len());
            let end = (offset + page_size).min(source.len());
            let chunk = &source[start..end];
            // SAFETY: All pages belong to the allocation. The mapping is local, and only byte
            // operations run while it is active.
            unsafe {
                let page = bindings::nth_page(self.page.as_ptr(), index as _);
                let mapping = bindings::kmap_local_page(page);
                let pointer = mapping.cast::<u8>();
                pointer.copy_from_nonoverlapping(chunk.as_ptr(), chunk.len());
                pointer.add(chunk.len()).write_bytes(0, page_size - chunk.len());
                bindings::kunmap_local(mapping);
            }
        }
        Ok(())
    }

    /// # Safety
    /// The area belongs to the kernel and remains accessible until the page is released.
    pub(super) unsafe fn allocate(
        area: NonNull<bindings::cma>,
        region: PoolRegion,
        bytes: usize,
    ) -> Result<Self> {
        let page_size = bindings::PAGE_SIZE as usize;
        if bytes == 0 || bytes as u64 > region.length() {
            return Err(EINVAL);
        }
        let count = bytes.div_ceil(page_size);
        let span = count.checked_mul(page_size).ok_or(EOVERFLOW)? as u64;
        if span > region.length() {
            return Err(ERANGE);
        }
        let page = NonNull::new(unsafe { cma_alloc(area.as_ptr(), count, 0, true) })
            .ok_or(ENOMEM)?;
        let allocation = Self { area, page, count };
        if !region.accepts_image(allocation.physical_address(), span, page_size as u64, u64::from(u32::MAX)) {
            allocation.release()?;
            return Err(ERANGE);
        }
        Ok(allocation)
    }
}

impl CmaImagePages {
    pub(super) fn release(mut self) -> Result {
        self.release_pages()
    }

    fn release_pages(&mut self) -> Result {
        let count = core::mem::take(&mut self.count);
        if count == 0 {
            return Ok(());
        }
        // SAFETY: The object alone owns the specified range of pages.
        unsafe { cma_release(self.area.as_ptr(), self.page.as_ptr(), count) }
            .then_some(())
            .ok_or(EIO)
    }
}

impl Drop for CmaImagePages {
    fn drop(&mut self) {
        if self.release_pages().is_err() {
            pr_err!("trustzone: CMA image pages release failed\n");
        }
    }
}
