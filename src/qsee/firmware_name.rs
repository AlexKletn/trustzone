use core::ffi::CStr;
use super::segment_name::SegmentName;

const CAPACITY: usize = 64;
const SUFFIX_AND_NUL: usize = 5;
const SEGMENT_LIMIT: usize = 99;

#[derive(Clone)]
pub(crate) struct FirmwareName {
    metadata: [u8; CAPACITY],
    stem_len: usize,
}

impl FirmwareName {
    pub(crate) fn new(name: &[u8]) -> Option<Self> {
        if name.is_empty() || name.len() > CAPACITY - SUFFIX_AND_NUL
            || name == b"." || name == b".."
            || name.iter().any(|byte| !byte.is_ascii_graphic() || matches!(byte, b'/' | b'\\'))
        {
            return None;
        }
        let mut metadata = [0; CAPACITY];
        metadata[..name.len()].copy_from_slice(name);
        metadata[name.len()..name.len() + 4].copy_from_slice(b".mdt");
        Some(Self { metadata, stem_len: name.len() })
    }

    pub(crate) fn metadata(&self) -> &CStr {
        CStr::from_bytes_until_nul(&self.metadata).expect("имя метаданных оканчивается нулём")
    }

    pub(crate) fn segment(&self, index: usize) -> Option<SegmentName> {
        if index >= SEGMENT_LIMIT { return None; }
        let mut bytes = [0; CAPACITY];
        bytes[..self.stem_len].copy_from_slice(&self.metadata[..self.stem_len]);
        bytes[self.stem_len..self.stem_len + 4].copy_from_slice(b".b00");
        bytes[self.stem_len + 2] += (index / 10) as u8;
        bytes[self.stem_len + 3] += (index % 10) as u8;
        Some(SegmentName(bytes))
    }
}
