use core::ffi::CStr;

const CAPACITY: usize = 64;

#[derive(Clone, Copy)]
pub(crate) struct ResidentName([u8; CAPACITY]);

impl ResidentName {
    pub(crate) fn new(name: &[u8]) -> Option<Self> {
        if name.is_empty()
            || name.len() >= CAPACITY
            || !name.iter().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_'))
            || matches!(name, b"." | b"..")
        {
            return None;
        }
        let mut bytes = [0; CAPACITY];
        bytes[..name.len()].copy_from_slice(name);
        Some(Self(bytes))
    }

    pub(crate) fn as_c_str(&self) -> &CStr {
        CStr::from_bytes_until_nul(&self.0).expect("QSEE application name is NUL-terminated")
    }
}
