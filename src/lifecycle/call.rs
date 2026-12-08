use super::Application;

#[derive(Debug)]
pub(crate) struct Call<'a> {
    pub(super) application: Application<'a>,
    pub(super) ticket: crate::core::Call<'a>,
}
