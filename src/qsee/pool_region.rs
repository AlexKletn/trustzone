#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct PoolRegion {
    start: u64,
    length: u64,
}

impl PoolRegion {
    pub(crate) fn from_inclusive(start: u64, end: u64, page_size: u64) -> Option<Self> {
        if start == 0 || !page_size.is_power_of_two() { return None; }
        let length = end.checked_add(1)?.checked_sub(start)?;
        if length == 0 || start % page_size != 0 || length % page_size != 0 { return None; }
        Some(Self { start, length })
    }

    pub(crate) fn start(self) -> u64 {
        self.start
    }

    pub(crate) fn length(self) -> u64 {
        self.length
    }

    pub(crate) fn is_full_span(self, start: u64, length: u64) -> bool {
        self.start == start && self.length == length
    }

    pub(crate) fn accepts_image(self, start: u64, length: u64, alignment: u64, last_address: u64) -> bool {
        if length == 0 || !alignment.is_power_of_two() || start % alignment != 0 {
            return false;
        }
        let Some(end) = start.checked_add(length) else {
            return false;
        };
        start >= self.start && end <= self.start + self.length && end - 1 <= last_address
    }
}
