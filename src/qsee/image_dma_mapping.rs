use core::ptr::NonNull;
use kernel::{bindings, prelude::*};
use super::cma_image_pages::CmaImagePages;

const DIRECTION: bindings::dma_data_direction = bindings::dma_data_direction_DMA_TO_DEVICE;
const MAPPING_ERROR: bindings::dma_addr_t = bindings::dma_addr_t::MAX;

pub(super) struct ImageDmaMapping {
    device: NonNull<bindings::device>,
    address: bindings::dma_addr_t,
    image: Option<CmaImagePages>,
}

impl ImageDmaMapping {
    /// # Safety
    /// The device's DMA configuration remains valid for the mapping's lifetime. The buffer has
    /// not been exposed to QSEE. The caller prevents CPU writes.
    pub(super) unsafe fn map(
        device: NonNull<bindings::device>,
        image: CmaImagePages,
    ) -> Result<Self> {
        if cfg!(CONFIG_DMA_API_DEBUG) {
            return Err(ENOTSUPP);
        }
        let address = unsafe {
            bindings::dma_map_page_attrs(
                device.as_ptr(), image.first_page().as_ptr(), 0, image.span(), DIRECTION, 0,
            )
        };
        if address == MAPPING_ERROR {
            return Err(EIO);
        }
        let physical = image.physical_address();
        let mapping = Self { device, address, image: Some(image) };
        if address != physical {
            return Err(ERANGE);
        }
        Ok(mapping)
    }

    pub(super) fn address(&self) -> u64 {
        self.address
    }

    pub(super) fn span(&self) -> usize {
        self.image.as_ref().expect("mapping owns its pages").span()
    }

    pub(super) fn release(mut self) -> Result {
        self.unmap().ok_or(EIO)?.release()
    }

    fn unmap(&mut self) -> Option<CmaImagePages> {
        let image = self.image.take()?;
        // SAFETY: The object owns the mapping and retains its pages through unmap.
        unsafe {
            bindings::dma_unmap_page_attrs(
                self.device.as_ptr(), self.address, image.span(), DIRECTION, 0,
            );
        }
        Some(image)
    }
}

impl Drop for ImageDmaMapping {
    fn drop(&mut self) {
        drop(self.unmap());
    }
}
