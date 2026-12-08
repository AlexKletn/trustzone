use super::{
    image_bridge_handle::ImageBridgeHandle,
    resource::{HeldResource, ResourceHold},
};

#[must_use]
pub(super) struct RegisteredImageBridge<R: ResourceHold> {
    pub(super) owner: HeldResource<R>,
    pub(super) handle: ImageBridgeHandle,
}

impl<R: ResourceHold> RegisteredImageBridge<R> {
    pub(super) fn try_release(self) -> Result<(), Self> {
        let Self { owner, handle } = self;
        owner.try_release().map_err(|owner| Self { owner, handle })
    }
}
