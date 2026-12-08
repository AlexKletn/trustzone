use super::ResourceKey;

#[must_use]
#[derive(Debug)]
pub(crate) struct Call<'a>(pub(super) &'a ResourceKey);
