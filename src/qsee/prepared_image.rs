use core::ptr::NonNull;
use kernel::{alloc::KVVec, bindings, prelude::*};
use crate::image::{self, ImageLengths, Metadata};
use super::{cma_image_pages::CmaImagePages, pool_region::PoolRegion};

pub(super) struct PreparedImage {
    pub(super) pages: CmaImagePages,
    pub(super) lengths: ImageLengths,
}

impl PreparedImage {
    /// # Safety
    /// The CMA pool remains available for the entire life of the image. The image has not yet
    /// been transmitted to QSEE, and preparation and release allow for sleep.
    pub(super) unsafe fn assemble(
        area: NonNull<bindings::cma>,
        region: PoolRegion,
        metadata: &Metadata<'_>,
        segments: &[Option<&[u8]>],
        lengths: ImageLengths,
    ) -> Result<Self> {
        let size = lengths.image as usize;
        let pool_size = usize::try_from(region.length()).map_err(|_| EOVERFLOW)?;
        if size > pool_size {
            return Err(ERANGE);
        }
        let mut bytes = KVVec::with_capacity(size, GFP_KERNEL)?;
        bytes.resize(size, 0, GFP_KERNEL)?;
        image::assemble(metadata, segments, &mut bytes).map_err(|_| EINVAL)?;
        let mut pages = unsafe { CmaImagePages::allocate(area, region, pool_size) }?;
        if !region.is_full_span(pages.physical_address(), pages.span() as u64) {
            return Err(ERANGE);
        }
        pages.copy_from(&bytes)?;
        Ok(Self { pages, lengths })
    }
}
