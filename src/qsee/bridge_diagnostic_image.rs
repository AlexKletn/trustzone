use super::{image_dma_mapping::ImageDmaMapping, image_retention::ImageRetention, resource::ResourceHold};

pub(crate) struct BridgeDiagnosticImage<L>(pub(super) ImageRetention<ImageDmaMapping, L>);

// SAFETY: Only construct this object when the attachment guarantees of `diagnose_bridge` hold.
unsafe impl<L: 'static> ResourceHold for BridgeDiagnosticImage<L> {}
