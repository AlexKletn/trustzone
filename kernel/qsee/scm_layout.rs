// SPDX-License-Identifier: GPL-2.0
//! Verification of areas prior to transfer to the exported SCM adapter.

#[derive(Clone, Copy)]
pub(crate) struct Region {
    pub(crate) virtual_address: usize,
    pub(crate) physical_address: u64,
    pub(crate) capacity: usize,
    pub(crate) length: usize,
}

/// SCM accepts the beginnings of two independent TZMem secretions rather than biases in them.
pub(crate) fn valid_pair(request: Region, response: Region) -> bool {
    let valid = |r: Region| {
        r.virtual_address != 0
            && r.physical_address != 0
            && r.length != 0
            && r.length <= r.capacity
            && r.virtual_address.checked_add(r.capacity).is_some()
            && r.physical_address.checked_add(r.capacity as u64).is_some()
    };
    if !valid(request) || !valid(response) {
        return false;
    }
    let virtual_overlap = request.virtual_address < response.virtual_address + response.capacity
        && response.virtual_address < request.virtual_address + request.capacity;
    let physical_overlap = request.physical_address
        < response.physical_address + response.capacity as u64
        && response.physical_address < request.physical_address + request.capacity as u64;
    !virtual_overlap && !physical_overlap
}

#[cfg(test)]
mod tests {
    use super::*;

    fn region(virtual_address: usize, physical_address: u64) -> Region {
        Region {
            virtual_address,
            physical_address,
            capacity: 128,
            length: 64,
        }
    }

    #[test]
    fn validates_ranges_and_both_address_spaces() {
        let a = region(0x1000, 0x3000);
        assert!(valid_pair(a, region(0x2000, 0x4000)));
        assert!(!valid_pair(a, region(0x1040, 0x4000)));
        assert!(!valid_pair(a, region(0x2000, 0x3040)));
        assert!(!valid_pair(
            a,
            Region {
                length: 129,
                ..region(0x2000, 0x4000)
            }
        ));
        assert!(!valid_pair(
            a,
            Region {
                length: 0,
                ..region(0x2000, 0x4000)
            }
        ));
        assert!(!valid_pair(a, region(usize::MAX - 20, 0x4000)));
        assert!(!valid_pair(a, region(0x2000, u64::MAX - 20)));
    }
}
