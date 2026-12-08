// SPDX-License-Identifier: GPL-2.0
//! Owning the pages of a reserved CMA pool for the TA input image.
//!
//! This is not a TZ access contract: the physical address, bridge, and cache matching are
//! verified separately before the area is transferred to a protected environment.

use core::{
    ffi::{c_char, c_void},
    mem::ManuallyDrop,
    ptr::{self, NonNull},
};
use kernel::{bindings, prelude::*};

use crate::image::{self, ImageLengths, Metadata};

const PAGE_SIZE: usize = 4096;
// Direction refers to the reading of an image by an external consumer.
const DMA_TO_DEVICE: i32 = 1;
const DMA_MAPPING_ERROR: u64 = u64::MAX;
// ARM64 linear map for a single supported configuration VA_BITS=48.
const LINEAR_START: u64 = 0xffff_0000_0000_0000;
const LINEAR_END: u64 = 0xffff_8000_0000_0000;

// The layout includes/linux/of_reserved_mem.h of the current ARM64 kernel.
#[repr(C)]
struct ReservedMemory {
    name: *const c_char,
    ops: *const c_void,
    base: u64,
    size: u64,
    private: *mut c_void,
}

unsafe extern "C" {
    fn __of_parse_phandle_with_args(
        node: *const c_void,
        name: *const c_char,
        cells: *const c_char,
        count: i32,
        index: i32,
        out: *mut c_void,
    ) -> i32;
    fn of_device_is_available(node: *const c_void) -> bool;
    fn of_device_is_compatible(node: *const c_void, compatible: *const c_char) -> i32;
    fn of_property_read_bool(node: *const c_void, name: *const c_char) -> bool;
    fn of_reserved_mem_lookup(node: *const c_void) -> *mut ReservedMemory;
    fn of_node_put(node: *mut c_void);
    fn cma_alloc(cma: *mut c_void, count: usize, align: u32, no_warn: bool) -> *mut c_void;
    fn cma_release(cma: *mut c_void, pages: *const c_void, count: usize) -> bool;
    fn get_device(dev: *mut c_void) -> *mut c_void;
    fn put_device(dev: *mut c_void);
    fn dma_map_page_attrs(
        dev: *mut c_void,
        page: *mut c_void,
        offset: usize,
        size: usize,
        direction: i32,
        attrs: usize,
    ) -> u64;
    fn dma_unmap_page_attrs(
        dev: *mut c_void,
        address: u64,
        size: usize,
        direction: i32,
        attrs: usize,
    );
    static memstart_addr: i64;
}

struct Node(NonNull<c_void>);
impl Drop for Node {
    fn drop(&mut self) {
        // SAFETY: A successful phandle parsing gave us one link to the node.
        unsafe { of_node_put(self.0.as_ptr()) };
    }
}

/// The region found at the binding stage; the CMA pool itself belongs to the core.
#[derive(Clone, Copy)]
pub(crate) struct ImagePool {
    pool: NonNull<c_void>,
    base: u64,
    size: u64,
}

// SAFETY: The CMA is stored in a static kernel array; its allocator itself synchronizes the
// output, and our fields do not change after creation.
unsafe impl Send for ImagePool {}
// SAFETY: Shared link does not circumvent exclusive ownership of pages issued by cma_alloc.
unsafe impl Sync for ImagePool {}

#[derive(Debug)]
pub(crate) enum PrepareError {
    Memory(Error),
    Image(image::Error),
}

impl ImagePool {
    /// Finds exactly the `reusable` CMA specified by the device in DT.
    ///
    /// # Safety
    /// Called in `probe` under the protection of the life cycle of the device. The node and
    /// its properties do not change until the end of this call and coincide with the processed
    /// kernel at boot: this depends on the type of `region.private`. The current kernel uses a
    /// proven ‘`struct reserved_mem`’ layout.
    pub(crate) unsafe fn discover(device: NonNull<bindings::device>) -> Result<Self> {
        if !cfg!(all(
            target_arch = "aarch64",
            CONFIG_ARM64_4K_PAGES,
            CONFIG_ARM64_VA_BITS_48,
            CONFIG_CMA,
            CONFIG_OF_RESERVED_MEM,
            not(CONFIG_HIGHMEM),
            not(CONFIG_KASAN),
            not(CONFIG_DEBUG_VIRTUAL),
            not(CONFIG_ARCH_HAS_FLUSH_ON_KUNMAP)
        )) {
            return Err(ENOTSUPP);
        }
        let source = unsafe { (*device.as_ptr()).of_node };
        if source.is_null() {
            return Err(ENODEV);
        }
        // SAFETY: The kernel fills in the structure and links to args.np when successful.
        let mut args: bindings::of_phandle_args = unsafe { core::mem::zeroed() };
        let status = unsafe {
            __of_parse_phandle_with_args(
                source.cast(),
                c"memory-region".as_ptr(),
                ptr::null(),
                0,
                0,
                (&mut args as *mut bindings::of_phandle_args).cast(),
            )
        };
        if status < 0 {
            return Err(Error::from_errno(status));
        }
        if status != 0 {
            return Err(EINVAL);
        }
        let target = Node(NonNull::new(args.np.cast()).ok_or(ENODEV)?);
        let target_ptr = target.0.as_ptr();
        // Reusable distinguishes a CMA from a second shared-dma-pool processor.
        let suitable = unsafe {
            of_device_is_available(target_ptr)
                && of_device_is_compatible(target_ptr, c"shared-dma-pool".as_ptr()) != 0
                && of_property_read_bool(target_ptr, c"reusable".as_ptr())
                && !of_property_read_bool(target_ptr, c"no-map".as_ptr())
        };
        if !suitable {
            return Err(ENODEV);
        }
        // SAFETY: The target holds the link to the found node. The reserved_mem record and the
        // CMA pool are created at boot and exist until the kernel is completed.
        let region = unsafe { of_reserved_mem_lookup(target_ptr) };
        let region = NonNull::new(region).ok_or(ENODEV)?;
        let region = unsafe { region.as_ref() };
        let pool = NonNull::new(region.private).ok_or(ENODEV)?;
        let end = region
            .base
            .checked_add(region.size.checked_sub(1).ok_or(EINVAL)?)
            .ok_or(EINVAL)?;
        if region.base % PAGE_SIZE as u64 != 0
            || region.size % PAGE_SIZE as u64 != 0
            || end > u32::MAX as u64
        {
            return Err(EINVAL);
        }
        Ok(Self {
            pool,
            base: region.base,
            size: region.size,
        })
    }

    /// Selects and collects an input image into the CMA’s own pages.
    ///
    /// # Safety
    /// The challenge and destruction of the returned object takes place in a context where
    /// sleep is permitted. The Owner excludes external access to dedicated pages and does not
    /// transmit them to devices or TZ until an explicit `expose`.
    pub(crate) unsafe fn prepare_image(
        &self,
        metadata: &Metadata<'_>,
        segments: &[Option<&[u8]>],
    ) -> core::result::Result<CmaImage, PrepareError> {
        // SAFETY: Ownership restrictions and context are conveyed to the caller.
        unsafe { self.prepare_image_in(metadata, segments, ImageExtent::Image) }
    }

    /// Takes up all the pages of the pile before the possible registration of the bridge on
    /// it.
    ///
    /// # Safety
    /// `prepare_image` requirements apply. Exclusive ownership of pages does not confirm the
    /// absence of a previously registered SHM bridge and does not allow access to TZ or
    /// transfer of an SCM address.
    pub(crate) unsafe fn prepare_exclusive_image(
        &self,
        metadata: &Metadata<'_>,
        segments: &[Option<&[u8]>],
    ) -> core::result::Result<CmaImage, PrepareError> {
        // SAFETY: Ownership restrictions and context are conveyed to the caller.
        unsafe { self.prepare_image_in(metadata, segments, ImageExtent::EntirePool) }
    }

    unsafe fn prepare_image_in(
        &self,
        metadata: &Metadata<'_>,
        segments: &[Option<&[u8]>],
        extent: ImageExtent,
    ) -> core::result::Result<CmaImage, PrepareError> {
        let lengths = image::measure(metadata, segments).map_err(PrepareError::Image)?;
        // Stock qseecom_start_app @0x7dff28-30 adds a page and rounds it up.
        let image_bytes = (lengths.image as usize)
            .checked_add(PAGE_SIZE)
            .ok_or(PrepareError::Memory(EINVAL))?
            & !(PAGE_SIZE - 1);
        if image_bytes == 0 || image_bytes as u64 > self.size {
            return Err(PrepareError::Memory(EINVAL));
        }
        let bytes = match extent {
            ImageExtent::Image => image_bytes,
            ImageExtent::EntirePool => {
                usize::try_from(self.size).map_err(|_| PrepareError::Memory(EINVAL))?
            }
        };
        if bytes == 0 || bytes % PAGE_SIZE != 0 {
            return Err(PrepareError::Memory(EINVAL));
        }
        let count = bytes / PAGE_SIZE;
        // SAFETY: The pool is derived from initialized reserved-memory; sleep is permitted.
        let pages = NonNull::new(unsafe { cma_alloc(self.pool.as_ptr(), count, 0, false) })
            .ok_or(PrepareError::Memory(ENOMEM))?;
        let mut allocation = CmaImage {
            pool: self.pool,
            pages,
            count,
            physical: 0,
            lengths,
        };
        // For HIGHMEM, this display would be local; this configuration is prohibited.
        let mapping = unsafe { bindings::kmap_local_page(pages.as_ptr().cast()) };
        if mapping.is_null() {
            return Err(PrepareError::Memory(EFAULT));
        }
        let virtual_start = mapping as u64;
        let memstart = unsafe { memstart_addr };
        let physical =
            physical_in_region(virtual_start, memstart, bytes as u64, self.base, self.size);
        unsafe { bindings::kunmap_local(mapping) };
        allocation.physical = physical.ok_or(PrepareError::Memory(EINVAL))?;
        if extent == ImageExtent::EntirePool && allocation.physical != self.base {
            return Err(PrepareError::Memory(EINVAL));
        }
        // In the verified configuration, the CMA allocates a single continuous area in the
        // linear map. We build a self-directed address at __phys_to_virt, rather than using
        // the kap pointer after kunmap; all bytes are initialized.
        let linear = LINEAR_START
            | allocation
                .physical
                .checked_sub(memstart as u64)
                .ok_or(PrepareError::Memory(EINVAL))?;
        if linear != virtual_start {
            return Err(PrepareError::Memory(EINVAL));
        }
        let pointer = core::ptr::with_exposed_provenance_mut::<u8>(linear as usize);
        unsafe { pointer.write_bytes(0, bytes) };
        let destination = unsafe { core::slice::from_raw_parts_mut(pointer, bytes) };
        image::assemble(metadata, segments, destination).map_err(PrepareError::Image)?;
        Ok(allocation)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ImageExtent {
    Image,
    EntirePool,
}

fn physical_in_region(
    virtual_start: u64,
    memstart: i64,
    size: u64,
    base: u64,
    region_size: u64,
) -> Option<u64> {
    let memstart = u64::try_from(memstart).ok()?;
    if memstart & 1 != 0
        || size == 0
        || virtual_start < LINEAR_START
        || virtual_start.checked_add(size)? > LINEAR_END
    {
        return None;
    }
    let physical = virtual_start
        .checked_sub(LINEAR_START)?
        .checked_add(memstart)?;
    let end = physical.checked_add(size)?;
    let region_end = base.checked_add(region_size)?;
    (physical % PAGE_SIZE as u64 == 0 && physical >= base && end <= region_end).then_some(physical)
}

/// Allocation prior to address transfer; free when destroyed in a sleeping context.
pub(crate) struct CmaImage {
    pool: NonNull<c_void>,
    pages: NonNull<c_void>,
    count: usize,
    physical: u64,
    lengths: ImageLengths,
}

// SAFETY: The sole owner of the CMA pages is transferred along with the addresses; access to
// the data and the context of possible release remain his responsibility.
unsafe impl Send for CmaImage {}

impl CmaImage {
    pub(crate) fn lengths(&self) -> ImageLengths {
        self.lengths
    }

    /// Holds pages after possible transmission to a protected environment.
    pub(crate) fn expose(self) -> ExposedImage {
        ExposedImage(ManuallyDrop::new(self))
    }

    /// Transfers ownership of the DMA API image and synchronizes it for reading. A
    /// non-matching physical DMA address for this path is not allowed.
    ///
    /// # Safety
    /// `dev` must be an incoherent DMA device with confirmed direct mapping without IOMMU and
    /// bounce buffer; it must remain tethered and keep the DMA settings to the explicit
    /// `finish` returned object. The caller excludes access to the CPU and other devices after
    /// display. The success does not confirm TZ's rights to the domain and does not allow an
    /// SCM call.
    pub(crate) unsafe fn map_for_device(
        self,
        dev: NonNull<bindings::device>,
    ) -> core::result::Result<MappedImage, (Error, Self)> {
        // Dma_mapping_error is here inline and absent in Rust bindings; with the DMA API
        // DEBUG, a simple validation of the value would miss the accounting.
        if cfg!(CONFIG_DMA_API_DEBUG) {
            return Err((ENOTSUPP, self));
        }
        let Some(size) = self.count.checked_mul(PAGE_SIZE) else {
            return Err((EINVAL, self));
        };
        // SAFETY: The caller transmits a live struct device; the link only holds the object
        // itself, not its devres or DMA settings after detachment.
        let Some(held) = NonNull::new(unsafe { get_device(dev.as_ptr().cast()) }) else {
            return Err((ENODEV, self));
        };
        // SAFETY: The pages are self-owned, continuous, and live; the caller's contract
        // ensures the validity of the DMA device.
        let address = unsafe {
            dma_map_page_attrs(
                dev.as_ptr().cast(),
                self.pages.as_ptr(),
                0,
                size,
                DMA_TO_DEVICE,
                0,
            )
        };
        if address == DMA_MAPPING_ERROR {
            // SAFETY: The link is obtained by get_device above; no display is created.
            unsafe { put_device(held.as_ptr()) };
            return Err((ENOMEM, self));
        }
        if address != self.physical {
            // SAFETY: Mapping is created above and has not yet been transferred to the
            // consumer.
            unsafe { dma_unmap_page_attrs(dev.as_ptr().cast(), address, size, DMA_TO_DEVICE, 0) };
            // SAFETY: The link is received by get_device and is no longer needed.
            unsafe { put_device(held.as_ptr()) };
            return Err((EINVAL, self));
        }
        Ok(MappedImage {
            image: ManuallyDrop::new(self),
            dev: held,
            address,
            size,
        })
    }

    /// Only an image that has not yet been transmitted or returned after reclaim is released.
    pub(crate) fn release(self) -> bool {
        let this = ManuallyDrop::new(self);
        // SAFETY: The owner keeps the pages until an explicit release or reclaim.
        unsafe { cma_release(this.pool.as_ptr(), this.pages.as_ptr(), this.count) }
    }
}

/// DMA displays and pages are held at an unknown call outcome. The display itself does not
/// hold the devres after the detachment of the device.
pub(crate) struct MappedImage {
    image: ManuallyDrop<CmaImage>,
    dev: NonNull<c_void>,
    address: u64,
    size: usize,
}

impl MappedImage {
    pub(crate) fn physical_address(&self) -> u64 {
        self.image.physical
    }

    pub(crate) fn lengths(&self) -> ImageLengths {
        self.image.lengths
    }

    /// The size of the fixed DMA display, including page filling.
    pub(crate) fn allocation_size(&self) -> usize {
        self.size
    }

    /// Remove the DMA display and return the page owner.
    ///
    /// # Safety
    /// All participants, including TZ, have terminated access to the area. The DMA device is
    /// still tethered and its DMA setting has not changed after the map.
    pub(crate) unsafe fn finish(self) -> CmaImage {
        // SAFETY: The mapping belongs to the self, and the termination conditions and the life
        // of the device are confirmed by the caller.
        unsafe {
            dma_unmap_page_attrs(self.dev.as_ptr(), self.address, self.size, DMA_TO_DEVICE, 0);
            put_device(self.dev.as_ptr());
        };
        ManuallyDrop::into_inner(self.image)
    }
}

impl Drop for CmaImage {
    fn drop(&mut self) {
        // SAFETY: Before exposure or after reclaim, TA cannot access the pages.
        if !unsafe { cma_release(self.pool.as_ptr(), self.pages.as_ptr(), self.count) } {
            pr_warn!("spinel-fp: cma image release failed\n");
        }
    }
}

/// The loss of value does not return pages to the CMA with an unknown result.
pub(crate) struct ExposedImage(ManuallyDrop<CmaImage>);

impl ExposedImage {
    /// The address is not yet a confirmation of TZ access or coherence.
    pub(crate) fn physical_address(&self) -> u64 {
        self.0.physical
    }
    pub(crate) fn lengths(&self) -> ImageLengths {
        self.0.lengths
    }

    /// # Safety
    /// All participants have terminated access, and the bridge has been removed with a
    /// confirmed outcome; the destruction of the returned image is allowed in the current
    /// context.
    pub(crate) unsafe fn reclaim(self) -> CmaImage {
        ManuallyDrop::into_inner(self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::sync::atomic::Ordering;

    fn fake_image() -> CmaImage {
        CmaImage {
            pool: NonNull::dangling(),
            pages: NonNull::dangling(),
            count: 1,
            physical: 0x1234_0000,
            lengths: ImageLengths {
                metadata: 1,
                image: 1,
            },
        }
    }

    #[test]
    fn dma_mapping_must_match_physical_and_survives_uncertain_drop() {
        let _lock = crate::TEST_LOCK.lock().unwrap();
        crate::RELEASES.store(0, Ordering::SeqCst);
        crate::UNMAPS.store(0, Ordering::SeqCst);
        crate::DEVICE_PUTS.store(0, Ordering::SeqCst);
        crate::MAP_ADDRESS.store(0x5678_0000, Ordering::SeqCst);
        // SAFETY: The test uses only DMA API imitation.
        let rejected = unsafe { fake_image().map_for_device(NonNull::dangling()) };
        assert!(matches!(rejected, Err((EINVAL, _))));
        drop(rejected);
        assert_eq!(crate::UNMAPS.load(Ordering::SeqCst), 1);
        assert_eq!(crate::RELEASES.load(Ordering::SeqCst), 1);
        assert_eq!(crate::DEVICE_PUTS.load(Ordering::SeqCst), 1);

        crate::MAP_ADDRESS.store(0x1234_0000, Ordering::SeqCst);
        // SAFETY: The test uses only DMA API imitation.
        let mapped = unsafe { fake_image().map_for_device(NonNull::dangling()) }
            .unwrap_or_else(|_| panic!("отображение не создано"));
        assert_eq!(mapped.physical_address(), 0x1234_0000);
        drop(mapped);
        assert_eq!(crate::UNMAPS.load(Ordering::SeqCst), 1);
        assert_eq!(crate::RELEASES.load(Ordering::SeqCst), 1);
        assert_eq!(crate::DEVICE_PUTS.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn dma_mapping_unmaps_only_on_confirmed_finish() {
        let _lock = crate::TEST_LOCK.lock().unwrap();
        crate::RELEASES.store(0, Ordering::SeqCst);
        crate::UNMAPS.store(0, Ordering::SeqCst);
        crate::DEVICE_PUTS.store(0, Ordering::SeqCst);
        crate::MAP_ADDRESS.store(0x1234_0000, Ordering::SeqCst);
        // SAFETY: The test uses only DMA API imitation.
        let mapped = unsafe { fake_image().map_for_device(NonNull::dangling()) }
            .unwrap_or_else(|_| panic!("отображение не создано"));
        // SAFETY: The fictitious consumer does not retain references to memory.
        let image = unsafe { mapped.finish() };
        assert_eq!(crate::UNMAPS.load(Ordering::SeqCst), 1);
        assert_eq!(crate::DEVICE_PUTS.load(Ordering::SeqCst), 1);
        assert_eq!(crate::RELEASES.load(Ordering::SeqCst), 0);
        drop(image);
        assert_eq!(crate::RELEASES.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn failed_dma_mapping_releases_reference_without_unmapping() {
        let _lock = crate::TEST_LOCK.lock().unwrap();
        crate::RELEASES.store(0, Ordering::SeqCst);
        crate::UNMAPS.store(0, Ordering::SeqCst);
        crate::DEVICE_PUTS.store(0, Ordering::SeqCst);
        crate::MAP_ADDRESS.store(usize::MAX, Ordering::SeqCst);
        // SAFETY: The test uses only DMA API imitation.
        let rejected = unsafe { fake_image().map_for_device(NonNull::dangling()) };
        assert!(matches!(rejected, Err((ENOMEM, _))));
        drop(rejected);
        assert_eq!(crate::UNMAPS.load(Ordering::SeqCst), 0);
        assert_eq!(crate::DEVICE_PUTS.load(Ordering::SeqCst), 1);
        assert_eq!(crate::RELEASES.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn physical_bounds_reject_overflow_and_foreign_or_non_linear_addresses() {
        let region = 0xfe80_0000;
        let length = 20 * 1024 * 1024;
        let start = LINEAR_START + (region - 0x8000_0000);
        assert_eq!(
            physical_in_region(start, 0x8000_0000, 8 * 1024 * 1024, region, length),
            Some(region)
        );
        assert_eq!(
            physical_in_region(
                start - PAGE_SIZE as u64,
                0x8000_0000,
                PAGE_SIZE as u64,
                region,
                length
            ),
            None
        );
        assert_eq!(
            physical_in_region(
                start,
                0x8000_0000,
                length + PAGE_SIZE as u64,
                region,
                length
            ),
            None
        );
        assert_eq!(
            physical_in_region(start + 1, 0x8000_0000, PAGE_SIZE as u64, region, length),
            None
        );
        assert_eq!(
            physical_in_region(LINEAR_END, 0x8000_0000, PAGE_SIZE as u64, region, length),
            None
        );
        assert_eq!(
            physical_in_region(start, -1, PAGE_SIZE as u64, region, length),
            None
        );
        assert_eq!(
            physical_in_region(start, 0x8000_0000, u64::MAX, region, length),
            None
        );
    }

    #[test]
    fn allocation_failure_releases_own_pages_but_exposure_retains_them() {
        let _lock = crate::TEST_LOCK.lock().unwrap();
        crate::RELEASES.store(0, Ordering::SeqCst);
        let pool = ImagePool {
            pool: NonNull::dangling(),
            base: 0xfe80_0000,
            size: 20 * 1024 * 1024,
        };
        let mut raw = [0u8; 120];
        raw[..4].copy_from_slice(b"\x7fELF");
        raw[4..7].copy_from_slice(&[2, 1, 1]);
        raw[32..40].copy_from_slice(&64u64.to_le_bytes());
        raw[54..56].copy_from_slice(&56u16.to_le_bytes());
        raw[56..58].copy_from_slice(&1u16.to_le_bytes());
        raw[96..104].copy_from_slice(&1u64.to_le_bytes());
        let metadata = Metadata::parse(&raw).unwrap();
        let segment = [7u8];
        // SAFETY: fake CMA does not access hardware; this thread may sleep.
        let result = unsafe { pool.prepare_image(&metadata, &[Some(&segment)]) };
        assert!(matches!(result, Err(PrepareError::Memory(EFAULT))));
        assert_eq!(crate::RELEASES.load(Ordering::SeqCst), 1);

        let image = CmaImage {
            pool: NonNull::dangling(),
            pages: NonNull::dangling(),
            count: 1,
            physical: region_address(),
            lengths: ImageLengths {
                metadata: 1,
                image: 1,
            },
        };
        drop(image.expose());
        assert_eq!(crate::RELEASES.load(Ordering::SeqCst), 1);

        let image = CmaImage {
            pool: NonNull::dangling(),
            pages: NonNull::dangling(),
            count: 1,
            physical: region_address(),
            lengths: ImageLengths {
                metadata: 1,
                image: 1,
            },
        };
        // SAFETY: The test does not create a protected environment, nor does it create a
        // bridge.
        let reclaimed = unsafe { image.expose().reclaim() };
        assert!(reclaimed.release());
        assert_eq!(crate::RELEASES.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn exclusive_image_requests_whole_pool_and_releases_after_mapping_failure() {
        let _lock = crate::TEST_LOCK.lock().unwrap();
        crate::RELEASES.store(0, Ordering::SeqCst);
        crate::ALLOC_PAGES.store(0, Ordering::SeqCst);
        let pool = ImagePool {
            pool: NonNull::dangling(),
            base: 0xfe80_0000,
            size: 20 * 1024 * 1024,
        };
        let mut raw = [0u8; 120];
        raw[..4].copy_from_slice(b"\x7fELF");
        raw[4..7].copy_from_slice(&[2, 1, 1]);
        raw[32..40].copy_from_slice(&64u64.to_le_bytes());
        raw[54..56].copy_from_slice(&56u16.to_le_bytes());
        raw[56..58].copy_from_slice(&1u16.to_le_bytes());
        raw[96..104].copy_from_slice(&1u64.to_le_bytes());
        let metadata = Metadata::parse(&raw).unwrap();
        // SAFETY: fake CMA does not access hardware; this thread may sleep.
        let result = unsafe { pool.prepare_exclusive_image(&metadata, &[Some(&[7])]) };
        assert!(matches!(result, Err(PrepareError::Memory(EFAULT))));
        assert_eq!(
            crate::ALLOC_PAGES.load(Ordering::SeqCst),
            20 * 1024 * 1024 / PAGE_SIZE
        );
        assert_eq!(crate::RELEASES.load(Ordering::SeqCst), 1);
    }

    fn region_address() -> u64 {
        0xfe80_0000
    }
}
