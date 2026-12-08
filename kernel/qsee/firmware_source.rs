use core::ffi::CStr;
use kernel::prelude::*;

pub(crate) trait FirmwareSource {
    fn metadata(&self) -> &CStr;
    fn segment(&self, index: usize, name: &mut [u8; 64]) -> Result<()>;
    fn image_limit(&self) -> usize;
}
