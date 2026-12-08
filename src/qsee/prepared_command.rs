use core::{ffi::c_void, ops::Range};
use kernel::{error::to_result, prelude::*};

use super::{AddressPatch, command_buffer::CommandBuffer};

const BUFFER_ALIGNMENT: usize = 64;
pub(crate) const MAX_PATCHES: usize = 4;

unsafe extern "C" {
    fn qcom_scm_qseecom_app_send(
        id: u32,
        request: *mut c_void,
        request_len: usize,
        response: *mut c_void,
        response_len: usize,
    ) -> i32;
}

#[must_use]
pub(crate) struct PreparedCommand {
    buffer: CommandBuffer,
    request_len: usize,
    response: Range<usize>,
    bodies: [Option<Range<usize>>; MAX_PATCHES],
}

impl PreparedCommand {
    /// # Safety
    /// The caller keeps SCM pool alive until the command is dropped.
    pub(crate) unsafe fn new<'a>(
        request: &[u8],
        response_length: usize,
        patches: impl Iterator<Item = (usize, &'a [u8])> + Clone,
    ) -> Result<Self> {
        let offsets = patches.clone().map(|(offset, _)| offset);
        if request.is_empty()
            || response_length == 0
            || !AddressPatch::valid_offsets(offsets, request.len())
        {
            return Err(EINVAL);
        }
        if patches.clone().count() > MAX_PATCHES {
            return Err(E2BIG);
        }
        let response_start = aligned_end(0, request.len(), BUFFER_ALIGNMENT)?;
        let page_size = kernel::bindings::PAGE_SIZE as usize;
        let first_body = aligned_end(response_start, response_length, page_size)?;
        let length = patches.clone().try_fold(first_body, |start, (_, body)| {
            if body.is_empty() {
                return Err(EINVAL);
            }
            aligned_end(start, body.len(), page_size)
        })?;
        let mut buffer = unsafe { CommandBuffer::allocate(length) }?;
        buffer.bytes_mut()[..request.len()].copy_from_slice(request);
        let mut body_start = first_body;
        let mut bodies = [const { None }; MAX_PATCHES];
        for (slot, (offset, body)) in bodies.iter_mut().zip(patches) {
            let address = buffer.physical_at(body_start)?;
            let end_address = buffer.physical_at(body_start + body.len() - 1)?;
            if address % page_size as u64 != 0 || end_address > u64::from(u32::MAX) {
                return Err(ERANGE);
            }
            let address_field = AddressPatch::new(offset, address).ok_or(ERANGE)?;
            let bytes = buffer.bytes_mut();
            bytes[body_start..body_start + body.len()].copy_from_slice(body);
            *slot = Some(body_start..body_start + body.len());
            if !AddressPatch::apply_all(&[address_field], &mut bytes[..request.len()]) {
                return Err(EINVAL);
            }
            body_start = aligned_end(body_start, body.len(), page_size)?;
        }
        Ok(Self {
            buffer,
            request_len: request.len(),
            response: response_start..response_start + response_length,
            bodies,
        })
    }

    /// # Safety
    /// Admission is recorded. On error, the caller fences the session and keeps the buffer
    /// pinned without accessing it again.
    pub(super) unsafe fn submit(&mut self, id: u32) -> Result {
        let start = self.buffer.bytes_mut().as_mut_ptr();
        let response = unsafe { start.add(self.response.start) };
        #[cfg(target_arch = "aarch64")]
        unsafe {
            core::arch::asm!("dsb sy", options(nostack, preserves_flags))
        };
        let status = unsafe {
            qcom_scm_qseecom_app_send(
                id,
                start.cast(),
                self.request_len,
                response.cast(),
                self.response.len(),
            )
        };
        #[cfg(target_arch = "aarch64")]
        unsafe {
            core::arch::asm!("dsb sy", options(nostack, preserves_flags))
        };
        if status > 0 {
            return Err(EIO);
        }
        to_result(status)
    }

    pub(crate) fn output(&mut self) -> (&[u8], impl Iterator<Item = &[u8]>) {
        let bytes = self.buffer.bytes_mut();
        (
            &bytes[self.response.clone()],
            self.bodies
                .iter()
                .flatten()
                .map(|range| &bytes[range.clone()]),
        )
    }
}

// SAFETY: This object exclusively owns the allocation from SCM pool. The boot profile and
// session references keep the pool alive. Leaking the object preserves the allocation.
unsafe impl crate::dispatch::RetainedBuffers for PreparedCommand {}

fn aligned_end(start: usize, length: usize, alignment: usize) -> Result<usize> {
    start
        .checked_add(length)
        .and_then(|end| end.checked_next_multiple_of(alignment))
        .ok_or(EOVERFLOW)
}
