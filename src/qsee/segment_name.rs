use core::ffi::CStr;

pub(crate) struct SegmentName(pub(super) [u8; 64]);

impl SegmentName {
    pub(crate) fn as_c_str(&self) -> &CStr {
        CStr::from_bytes_until_nul(&self.0).expect("имя сегмента оканчивается нулём")
    }
}
