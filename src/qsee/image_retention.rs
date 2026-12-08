#[must_use]
pub(super) struct ImageRetention<M, L> {
    mapping: Option<M>,
    _lease: L,
}

impl<M, L> ImageRetention<M, L> {
    pub(super) fn new(mapping: M, lease: L) -> Self {
        Self { mapping: Some(mapping), _lease: lease }
    }

    pub(super) fn mapping(&self) -> &M {
        self.mapping.as_ref().expect("image mapping is retained")
    }

    pub(super) fn take_mapping(&mut self) -> Option<M> {
        self.mapping.take()
    }
}
