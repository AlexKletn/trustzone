mod firmware_name;
mod address_patch;
#[cfg(not(test))]
mod command_buffer;
#[cfg(not(test))]
mod prepared_command;
mod application_target;
mod resident_name;
#[cfg(not(test))]
mod resident_application;
#[cfg(not(test))]
mod session_application;
#[cfg(not(test))]
pub(crate) use session_application::SessionApplication;
#[cfg(not(test))]
mod configuration;
#[cfg(not(test))]
mod image_pool_node;
#[cfg(not(test))]
mod image_pool_attachment;
#[cfg(not(test))]
mod cma_image_pages;
#[cfg(not(test))]
mod image_dma_mapping;
#[cfg(not(test))]
mod image_retention;
#[cfg(not(test))]
mod bridge_diagnostic_image;
#[cfg(not(test))]
mod diagnostic_mode;
#[cfg(not(test))]
mod application_diagnostic;
#[cfg(not(test))]
mod running_application;
#[cfg(not(test))]
mod loaded_application;
#[cfg(not(test))]
mod image_bridge_request;
#[cfg(not(test))]
mod image_bridge_handle;
#[cfg(not(test))]
mod image_bridge_scm;
#[cfg(not(test))]
mod image_bridge_retire_error;
#[cfg(not(test))]
mod registered_image_bridge;
#[cfg(not(test))]
mod named_firmware;
#[cfg(not(test))]
mod prepared_image;
#[cfg(not(test))]
mod node;
#[cfg(not(test))]
mod pool_region;
#[cfg(not(test))]
mod region_node;
#[cfg(not(test))]
mod scm_supplier;
pub(crate) mod resource;
mod segment_name;

pub(crate) use firmware_name::FirmwareName;
pub(crate) use address_patch::AddressPatch;
#[cfg(not(test))]
pub(crate) use prepared_command::{MAX_PATCHES, PreparedCommand};
pub(crate) use application_target::ApplicationTarget;
pub(crate) use resident_name::ResidentName;
#[cfg(not(test))]
pub(crate) use configuration::{CallerAccess, ConfigurationError, QseeConfiguration};
#[cfg(not(test))]
pub(crate) use image_pool_node::ImagePoolNode;
#[cfg(not(test))]
pub(crate) use image_pool_attachment::ImagePoolAttachment;
#[cfg(not(test))]
pub(crate) use scm_supplier::ScmSupplier;
#[cfg(not(test))]
pub(crate) use diagnostic_mode::DiagnosticMode;
#[cfg(not(test))]
pub(crate) type FirmwareSession<L> =
    loaded_application::LoadedApplication<bridge_diagnostic_image::BridgeDiagnosticImage<L>>;
