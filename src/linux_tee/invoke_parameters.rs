use kernel::{bindings, prelude::*};

use super::{
    invoke_patch::InvokePatch, invoke_snapshot::InvokeSnapshot, shared_memory::SharedMemory,
};
use crate::qsee::{AddressPatch, MAX_PATCHES};

pub(super) const MAX_PARAMS: usize = 2 + 2 * MAX_PATCHES;

pub(super) struct InvokeParameters<'a> {
    request: SharedMemory<'a>,
    response: SharedMemory<'a>,
    patches: [Option<InvokePatch<'a>>; MAX_PATCHES],
}

impl<'a> InvokeParameters<'a> {
    /// # Safety
    /// Every non-null SHM pointer is backed by a reference held by TEE core.
    pub(super) unsafe fn parse(params: &'a [bindings::tee_param]) -> Result<Self> {
        let [request, response, pairs @ ..] = params else {
            return Err(EINVAL);
        };
        if pairs.len() % 2 != 0 || params.len() > MAX_PARAMS {
            return Err(EINVAL);
        }
        let request = unsafe {
            SharedMemory::parse(request, bindings::TEE_IOCTL_PARAM_ATTR_TYPE_MEMREF_INPUT)
        }?;
        let response = unsafe {
            SharedMemory::parse(response, bindings::TEE_IOCTL_PARAM_ATTR_TYPE_MEMREF_OUTPUT)
        }?;
        let mut patches = [const { None }; MAX_PATCHES];
        for (slot, pair) in patches.iter_mut().zip(pairs.chunks_exact(2)) {
            if pair[0].attr != u64::from(bindings::TEE_IOCTL_PARAM_ATTR_TYPE_VALUE_INPUT) {
                return Err(EINVAL);
            }
            // SAFETY: The attr field identifies the union member.
            let value = unsafe { pair[0].u.value };
            if value.b != 0 || value.c != 0 {
                return Err(EINVAL);
            }
            let offset = usize::try_from(value.a).map_err(|_| EINVAL)?;
            let memory = unsafe {
                SharedMemory::parse(&pair[1], bindings::TEE_IOCTL_PARAM_ATTR_TYPE_MEMREF_INOUT)
            }?;
            *slot = Some(InvokePatch { offset, memory });
        }
        if !AddressPatch::valid_offsets(
            patches.iter().flatten().map(|patch| patch.offset),
            request.len(),
        ) {
            return Err(EINVAL);
        }
        Ok(Self {
            request,
            response,
            patches,
        })
    }

    fn snapshot(&self) -> Result<InvokeSnapshot> {
        let request = self.request.snapshot()?;
        let mut patches = [const { None }; MAX_PATCHES];
        for (slot, patch) in patches.iter_mut().zip(self.patches.iter().flatten()) {
            *slot = Some(patch.snapshot()?);
        }
        Ok(InvokeSnapshot { request, patches })
    }

    /// # Safety
    /// The session keeps SCM pool alive until the command is released.
    pub(super) unsafe fn prepare_command(&self) -> Result<crate::qsee::PreparedCommand> {
        let snapshot = self.snapshot()?;
        let bodies = snapshot
            .patches
            .iter()
            .flatten()
            .map(|(offset, body)| (*offset, body.bytes()));
        unsafe {
            crate::qsee::PreparedCommand::new(snapshot.request.bytes(), self.response.len(), bodies)
        }
    }

    pub(super) fn copy_output(&self, command: &mut crate::qsee::PreparedCommand) -> Result {
        let (response, bodies) = command.output();
        self.response.copy_output(response)?;
        for (patch, body) in self.patches.iter().flatten().zip(bodies) {
            patch.memory.copy_output(body)?;
        }
        Ok(())
    }
}
