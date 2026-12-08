use core::{pin::Pin, ptr::{NonNull, null_mut}, sync::atomic::{AtomicPtr, Ordering::Relaxed}};
use kernel::{alloc::KBox, bindings, error::to_result, prelude::*, sync::Mutex};
use super::cma_image_pages::CmaImagePages;
use super::image_dma_mapping::ImageDmaMapping;
use super::image_retention::ImageRetention;
use super::{bridge_diagnostic_image::BridgeDiagnosticImage, image_bridge_scm, resource::{HeldResource, ResourceKey}};
use super::image_bridge_request::ImageBridgeRequest;
use super::loaded_application::LoadedApplication;
use super::pool_region::PoolRegion;
use super::{ApplicationTarget, named_firmware::NamedFirmware, prepared_image::PreparedImage};

unsafe extern "C" {
    fn of_reserved_mem_device_init_by_idx(
        device: *mut bindings::device,
        node: *mut bindings::device_node,
        index: core::ffi::c_int,
    ) -> core::ffi::c_int;
    fn of_reserved_mem_device_release(device: *mut bindings::device);
}

static BRIDGE_DIAGNOSTIC: ResourceKey = ResourceKey::new();

pub(crate) struct ImagePoolAttachment {
    device: AtomicPtr<bindings::device>,
    region: PoolRegion,
    preparation: Pin<KBox<Mutex<()>>>,
}

impl ImagePoolAttachment {
    /// # Safety
    /// The device is in probe, and the caller owns the region attachment. On failure the
    /// object is released in probe. Otherwise it is released in unbind before DMA cleanup. The
    /// caller releases all DMA allocations before detaching the region.
    pub(crate) unsafe fn attach(device: *mut bindings::device, region: PoolRegion) -> Result<Self> {
        let preparation = KBox::pin_init(kernel::new_mutex!(()), GFP_KERNEL)?;
        let node = unsafe { (*device).of_node };
        to_result(unsafe { of_reserved_mem_device_init_by_idx(device, node, 0) })?;
        let attachment = Self { device: AtomicPtr::new(device), region, preparation };
        let area = NonNull::new(unsafe { (*device).cma_area }).ok_or(ENODEV)?;
        // SAFETY: The binding is maintained until the trial page is released.
        unsafe { CmaImagePages::allocate(area, region, bindings::PAGE_SIZE as usize) }?.release()?;
        Ok(attachment)
    }

    /// # Safety
    /// The call may sleep, and permission is checked first. The lease holds this CMA
    /// attachment until it is dropped. The result has not been exposed to QSEE.
    pub(super) unsafe fn prepare_image<L>(
        &self,
        target: &ApplicationTarget,
        lease: L,
    ) -> Result<(ImageRetention<ImageDmaMapping, L>, ImageBridgeRequest, crate::image::ImageLengths)> {
        let ApplicationTarget::Firmware { image, image_limit, .. } = target else {
            return Err(EINVAL);
        };
        let _preparation = self.preparation.lock();
        let device = NonNull::new(self.device.load(Relaxed)).ok_or(ENODEV)?;
        let area = NonNull::new(unsafe { (*device.as_ptr()).cma_area }).ok_or(ENODEV)?;
        let source = NamedFirmware::from_name(image, *image_limit);
        // SAFETY: The caller holds the device and the CMA until it is returned.
        let prepared = unsafe {
            crate::firmware::with_image(device.as_ptr(), &source, |metadata, segments, lengths| {
                PreparedImage::assemble(area, self.region, metadata, segments, lengths)
            })
        }?;
        // SAFETY: The device is held by the caller, QSEE access is still closed.
        let mapping = unsafe { ImageDmaMapping::map(device, prepared.pages) }?;
        let request = ImageBridgeRequest::new(self.region, mapping.address(), mapping.span() as u64)
            .ok_or(ERANGE)?;
        Ok((ImageRetention::new(mapping, lease), request, prepared.lengths))
    }

    pub(crate) fn detach(&self) {
        let device = self.device.swap(null_mut(), Relaxed);
        if !device.is_null() {
            let _preparation = self.preparation.lock();
            // SAFETY: New preparation is blocked, and in-progress preparation has returned its
            // resources.
            unsafe { of_reserved_mem_device_release(device) };
        }
    }

    /// # Safety
    /// The lease holds this CMA attachment until it is dropped. The call may sleep.
    pub(crate) unsafe fn diagnose_image(&self, target: &ApplicationTarget, lease: impl Sized) -> Result {
        let (image, _, lengths) = unsafe { self.prepare_image(target, lease) }?;
        drop(image);
        pr_info!("trustzone: QSEE image diagnostic complete, image size={}\n", lengths.image);
        Ok(())
    }

    /// # Safety
    /// The boot profile keeps SCM and the platform devices alive until reboot. The lease
    /// prevents CMA detachment. Stop all other TA loaders for the application test.
    pub(crate) unsafe fn diagnose_bridge(&self, target: &ApplicationTarget, lease: impl Sized + 'static, mode: super::DiagnosticMode) -> Result {
        let bridge = if matches!(mode, super::DiagnosticMode::Application) {
            // SAFETY: The caller excluded other loaders. This path submits no TA commands.
            let application = unsafe { self.open_firmware(target, lease) }
                .inspect_err(|error| pr_err!("trustzone: QSEE diagnostic TA open failed: {:?}\n", error))?;
            // SAFETY: The diagnostic pathway does not call TA commands.
            unsafe { application.stop() }
                .inspect_err(|error| pr_err!("trustzone: QSEE TA shutdown unconfirmed: {:?}\n", error))?
        } else {
            // SAFETY: The caller retains SCM and CMA binding.
            unsafe { self.claim_image(target, lease, || Ok(())) }?.0
        };
        // SAFETY: No TA uses a bridge.
        unsafe { Self::retire_image(bridge) }?;
        pr_info!("trustzone: QSEE SHM bridge diagnostic complete\n");
        Ok(())
    }

    /// # Safety
    /// All TA accesses have completed and new accesses are blocked. SCM remains available.
    pub(crate) unsafe fn close_firmware<L: 'static>(application: super::FirmwareSession<L>) -> Result {
        // SAFETY: Stop the TA before removing the bridge.
        let bridge = unsafe { application.stop() }?;
        unsafe { Self::retire_image(bridge) }
    }

    /// # Safety
    /// The boot profile keeps SCM alive, the lease holds the CMA attachment, and no external
    /// TA loader runs before confirmed shutdown.
    pub(crate) unsafe fn open_firmware<L: 'static>(
        &self,
        target: &ApplicationTarget,
        lease: L,
    ) -> Result<super::FirmwareSession<L>> {
        if !matches!(target, ApplicationTarget::Firmware { .. }) {
            return Err(EINVAL);
        }
        let name = target.name();
        // SAFETY: The lease holds CMA. The absence check runs while the resource key is held.
        let (bridge, lengths) = unsafe { self.claim_image(target, lease, || {
            super::application_diagnostic::require_absent(name)
        }) }?;
        let address = unsafe { bridge.owner.resource() }.0.mapping().address();
        // SAFETY: The address comes from this bridge's mapping. The lease keeps the resource
        // alive.
        unsafe { LoadedApplication::start(bridge, name, address, lengths) }
    }

    /// # Safety
    /// SCM and the CMA attachment remain alive until bridge removal is confirmed.
    unsafe fn claim_image<L: 'static>(
        &self,
        target: &ApplicationTarget,
        lease: L,
        check: impl FnOnce() -> Result,
    ) -> Result<(super::registered_image_bridge::RegisteredImageBridge<BridgeDiagnosticImage<L>>, crate::image::ImageLengths)> {
        let mut request = None;
        let owner = unsafe {
            HeldResource::claim(&BRIDGE_DIAGNOSTIC, || {
                check()?;
                let (image, args, lengths) = self.prepare_image(target, lease)?;
                request = Some((args, lengths));
                Ok::<_, Error>(BridgeDiagnosticImage(image))
            })
        }.map_err(|error| match error {
            super::resource::CreateError::Prepare(error) => error,
            super::resource::CreateError::Ownership(_) => EBUSY,
        })?;
        let (args, lengths) = request.expect("claim prepared the bridge request");
        let bridge = match unsafe { image_bridge_scm::register(owner, args) } {
            Ok(bridge) => bridge,
            Err((error, _owner)) => {
                pr_err!("trustzone: QSEE SHM bridge registration failed: {:?}\n", error);
                return Err(EIO);
            }
        };
        pr_info!("trustzone: QSEE SHM bridge registered\n");
        Ok((bridge, lengths))
    }

    /// # Safety
    /// All bridge users are stopped. The owner holds SCM and DMA.
    unsafe fn retire_image<L: 'static>(
        mut bridge: super::registered_image_bridge::RegisteredImageBridge<BridgeDiagnosticImage<L>>,
    ) -> Result {
        bridge.owner.owner().begin_drain().map_err(|_| EIO)?;
        unsafe {
            image_bridge_scm::retire(&mut bridge, |resource| {
                resource.0.take_mapping().ok_or(EIO)?.release()
            })
        }.map_err(|error| {
            pr_err!("trustzone: QSEE SHM bridge retirement failed: {:?}\n", error);
            EIO
        })?;
        bridge.try_release().map_err(|_| EIO)?;
        Ok(())
    }
}

impl Drop for ImagePoolAttachment {
    fn drop(&mut self) {
        self.detach();
    }
}
