use super::Application;
use crate::sessions::Context;

#[derive(Debug)]
pub(crate) struct Session<'a> {
    pub(super) application: Application<'a>,
    pub(super) context: Context<'a>,
}
