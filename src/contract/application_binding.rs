use super::ApplicationId;

#[derive(Debug)]
pub(crate) struct ApplicationBinding<T> {
    pub(crate) id: ApplicationId,
    pub(crate) target: T,
}
