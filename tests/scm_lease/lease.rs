use super::Gate;

pub(crate) struct Lease<'a>(pub(super) &'a Gate);

impl Drop for Lease<'_> {
    fn drop(&mut self) {
        self.0.release();
    }
}
