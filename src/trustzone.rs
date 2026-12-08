// SPDX-License-Identifier: GPL-2.0
use kernel::{bindings, device, dma::CoherentHandle, of, platform, prelude::*, sync::Arc};

#[path = "transport/mod.rs"]
mod transport;
mod linux_tee;
mod image;
mod firmware;
mod firmware_source;
mod qsee;
mod contract;
mod snapshot;
mod lifecycle;
#[path = "shared/dispatch/retained_buffers.rs"]
mod dispatch;
#[path = "shared/application_owner.rs"]
mod core;
#[path = "shared/application_sessions.rs"]
mod sessions;

use transport::{Availability, SelectionError, Transport};

unsafe extern "C" {
    fn qcom_scm_is_available() -> bool;
}

kernel::module_platform_driver! {
    type: TrustZone,
    name: "trustzone",
    description: "TrustZone transport selection",
    license: "GPL",
    imports_ns: ["DMA_BUF"],
    params: {
        transport: u32 {
            default: 0,
            description: "TrustZone transport: 0 QSEE, 1 QTEE",
        },
        diagnose_image: u32 {
            default: 0,
            description: "QSEE diagnostics: 0 disabled, 1 image, 2 SHM bridge, 3 TA start and stop, 4 TEE session lifecycle",
        },
    },
}

struct TrustZone {
    tee: linux_tee::Registration,
    attachment: Arc<qsee::ImagePoolAttachment>,
}

kernel::of_device_table!(
    OF_TABLE,
    MODULE_OF_TABLE,
    (),
    [(of::DeviceId::new(c"linux,trustzone-qsee-memory"), ())]
);

impl platform::Driver for TrustZone {
    type IdInfo = ();
    const OF_ID_TABLE: Option<of::IdTable<Self::IdInfo>> = Some(&OF_TABLE);

    fn probe(dev: &platform::Device<device::Core>, _: Option<&()>) -> impl PinInit<Self, Error> {
        Self::register(dev)
    }

    fn unbind(_: &platform::Device<device::Core>, this: ::core::pin::Pin<&Self>) {
        this.tee.unregister();
        this.attachment.detach();
    }
}

impl TrustZone {
    fn register(dev: &platform::Device<device::Core>) -> Result<Self> {
        let diagnostic = qsee::DiagnosticMode::select(*module_parameters::diagnose_image.value())?;
        let selected = transport::parse(*module_parameters::transport.value())
            .map_err(|_| EINVAL)?;
        let availability = match selected {
            Transport::Qsee if unsafe { qcom_scm_is_available() } => Availability::Present,
            _ => Availability::Absent,
        };
        transport::select(selected, availability).map_err(|error| match error {
            SelectionError::InvalidConfiguration => EINVAL,
            SelectionError::NotImplemented => ENOTSUPP,
            SelectionError::Unavailable => ENODEV,
        })?;
        let device: &device::Device<device::Core> = dev.as_ref();
        let raw = ::core::ptr::from_ref(device).cast::<bindings::device>().cast_mut();
        let supplier = qsee::ScmSupplier::find()?;
        // SAFETY: The binding is created for the current platform device in the probe.
        unsafe { supplier.link_consumer(raw) }?;
        // SAFETY: The probe holds the device and DMA configuration until it is returned.
        let image_pool_node = unsafe { qsee::ImagePoolNode::inspect(raw) }?;
        let region = image_pool_node.region();
        // SAFETY: Rollback is performed in probe, state release in unbind.
        let attachment = Arc::new(unsafe { qsee::ImagePoolAttachment::attach(raw, region) }?, GFP_KERNEL)?;
        {
            let allocation = CoherentHandle::alloc(
                unsafe { device.as_bound() },
                bindings::PAGE_SIZE as usize,
                GFP_KERNEL,
            )?;
            if !region.accepts_image(
                allocation.dma_handle(),
                allocation.size() as u64,
                bindings::PAGE_SIZE as u64,
                u64::from(u32::MAX),
            ) {
                return Err(ERANGE);
            }
        }
        let configuration = qsee::QseeConfiguration::load()?;
        let tee = linux_tee::Registration::new(
            &THIS_MODULE,
            configuration,
            attachment.clone(),
            diagnostic,
        )?;
        pr_info!("trustzone: QSEE image region base={:#x} size={:#x}\n", region.start(), region.length());
        Ok(Self { tee, attachment })
    }
}
