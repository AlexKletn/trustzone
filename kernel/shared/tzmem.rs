//! Ownership of one TZMem allocation and its pool.
//!
//! This adapter is not yet connected to QSEE. Transfer of addresses to a trusted environment
//! is allowed only through the `unsafe` border of the future session owner.

use core::{ffi::c_void, mem::ManuallyDrop, ptr::NonNull};
use kernel::{bindings, error::from_err_ptr, prelude::*};

#[cfg(CONFIG_QCOM_TZMEM_MODE_SHMBRIDGE)]
#[path = "arena_layout.rs"]
mod arena_layout;
#[cfg(CONFIG_QCOM_TZMEM_MODE_SHMBRIDGE)]
pub(crate) use arena_layout::ArenaLayout;
#[cfg(CONFIG_QCOM_TZMEM_MODE_SHMBRIDGE)]
#[path = "arena_gate.rs"]
mod arena_gate;
#[cfg(CONFIG_QCOM_TZMEM_MODE_SHMBRIDGE)]
pub(crate) use arena_gate::ArenaGate;

#[repr(C)]
struct Pool {
    _opaque: [u8; 0],
}

#[repr(C)]
struct PoolConfig {
    initial_size: usize,
    policy: i32,
    increment: usize,
    max_size: usize,
}

// Qcom_tzmem.h current kernel: QCOM_TZMEM_POLICY_STATIC.
const POLICY_STATIC: i32 = 1;

unsafe extern "C" {
    fn qcom_tzmem_pool_new(config: *const PoolConfig) -> *mut Pool;
    #[cfg(not(CONFIG_QCOM_TZMEM_MODE_SHMBRIDGE))]
    fn qcom_tzmem_pool_free(pool: *mut Pool);
    fn qcom_tzmem_alloc(pool: *mut Pool, size: usize, flags: u32) -> *mut c_void;
    #[cfg(not(CONFIG_QCOM_TZMEM_MODE_SHMBRIDGE))]
    fn qcom_tzmem_free(pointer: *mut c_void);
    fn qcom_tzmem_to_phys(pointer: *mut c_void) -> u64;
    #[cfg(CONFIG_QCOM_TZMEM_MODE_SHMBRIDGE)]
    fn qcom_tzmem_retains_failed_area() -> bool;
}

/// The only discharge in his own pool.
///
/// The pool and excretion are released in a sleeping context. The instance cannot be copied;
/// it does not provide secure references to TA memory.
pub(crate) struct Buffer {
    #[cfg_attr(CONFIG_QCOM_TZMEM_MODE_SHMBRIDGE, allow(dead_code))]
    pool: NonNull<Pool>,
    pointer: NonNull<c_void>,
    physical: u64,
    size: usize,
}

/// Three independent allocations for one consecutive queue of teams.
///
/// All portions are derived from one static pool and one SHM bridge; pool and portions are
/// held until turned off. Memory reuse is permitted only by the owner after the previous
/// command has been proven to have ended.
#[cfg(CONFIG_QCOM_TZMEM_MODE_SHMBRIDGE)]
pub(crate) struct CommandArena {
    pub(crate) request: Exposed,
    pub(crate) response: Exposed,
    pub(crate) body: Exposed,
}

// SAFETY: The exclusive owner synchronizes access to the allocations and the TA; the pointers
// themselves and the pool are stored for the lifetime of the core.
#[cfg(CONFIG_QCOM_TZMEM_MODE_SHMBRIDGE)]
unsafe impl Send for CommandArena {}

#[cfg(CONFIG_QCOM_TZMEM_MODE_SHMBRIDGE)]
impl CommandArena {
    /// Creates exactly one pool of commands per download. A failed attempt also consumes the
    /// quota: the bridge could have been preserved in a protected environment.
    ///
    /// # Safety
    /// Caller ensures SCM readiness, the absence of someone else’s bridge on dedicated pages,
    /// the life of its DMA device, and sleepy context. A single gate is used for all
    /// potentially intersecting resources and is stored until the termination of possible TZ
    /// calls.
    pub(crate) unsafe fn allocate(gate: &'static ArenaGate, layout: ArenaLayout) -> Result<Self> {
        let size = layout.pool_size(bindings::PAGE_SIZE as usize).ok_or(EINVAL)?;
        if !gate.claim() {
            return Err(EBUSY);
        }
        // SAFETY: The presence of the exported feature is a condition of assembly and loading;
        // the core holds the area on an indefinite bridge error.
        if !unsafe { qcom_tzmem_retains_failed_area() } {
            return Err(ENOTSUPP);
        }
        let config = PoolConfig {
            initial_size: size,
            policy: POLICY_STATIC,
            increment: 0,
            max_size: 0,
        };
        // SAFETY: Config has the layout of the current kernel and lives until it returns.
        let pool =
            NonNull::new(from_err_ptr(unsafe { qcom_tzmem_pool_new(&config) })?).ok_or(ENOMEM)?;
        let mut areas = [None, None, None];
        for (slot, requested) in areas.iter_mut().zip([layout.request, layout.response, layout.body]) {
            // SAFETY: The pool is created above, used by a single caller.
            let pointer = NonNull::new(unsafe {
                qcom_tzmem_alloc(pool.as_ptr(), requested, bindings::GFP_KERNEL)
            })
            .ok_or(ENOMEM)?;
            // SAFETY: Pointer is the beginning of a separate allocation of qcom_tzmem_alloc.
            let physical = unsafe { qcom_tzmem_to_phys(pointer.as_ptr()) };
            if physical == 0 {
                return Err(EIO);
            }
            *slot = Some(
                Buffer {
                    pool,
                    pointer,
                    physical,
                    size: requested,
                }
                .expose(),
            );
        }
        let [Some(request), Some(response), Some(body)] = areas else {
            return Err(EIO);
        };
        Ok(Self {
            request,
            response,
            body,
        })
    }
}

impl Buffer {
    /// Two independent discharges in one pool and one SHM bridge. The caller holds both
    /// discharges until the confirmed completion of the TZ.
    #[cfg(CONFIG_QCOM_TZMEM_MODE_SHMBRIDGE)]
    pub(crate) unsafe fn allocate_pair(size: usize) -> Result<(Exposed, Exposed)> {
        if size == 0 || !unsafe { qcom_tzmem_retains_failed_area() } {
            return Err(EINVAL);
        }
        let page_mask = bindings::PAGE_SIZE as usize - 1;
        let aligned = size.checked_add(page_mask).ok_or(EINVAL)? & !page_mask;
        let pool_size = aligned.checked_mul(2).ok_or(EINVAL)?;
        let config = PoolConfig {
            initial_size: pool_size,
            policy: POLICY_STATIC,
            increment: 0,
            max_size: 0,
        };
        // SAFETY: The caller provides the dormant context and lifespan of the pool.
        let pool = NonNull::new(from_err_ptr(unsafe { qcom_tzmem_pool_new(&config) })?)
            .ok_or(ENOMEM)?;
        let allocate = || -> Result<Exposed> {
            // SAFETY: The pool is created above and held until the TZ is completed.
            let pointer = NonNull::new(unsafe {
                qcom_tzmem_alloc(pool.as_ptr(), size, bindings::GFP_KERNEL)
            }).ok_or(ENOMEM)?;
            // SAFETY: The index belongs to the created TZMem pool.
            let physical = unsafe { qcom_tzmem_to_phys(pointer.as_ptr()) };
            if physical == 0 { return Err(EIO); }
            Ok(Buffer { pool, pointer, physical, size }.expose())
        };
        Ok((allocate()?, allocate()?))
    }

    /// # Safety
    /// The challenge and every possible destruction of a returned object or a reclaimed object
    /// takes place in a context where one can sleep. This requirement is retained when the
    /// object is transferred to another code.
    pub(crate) unsafe fn allocate(size: usize) -> Result<Self> {
        if size == 0 {
            return Err(EINVAL);
        }
        // In bridge mode, the module communicates only with the core, which holds the area in
        // case of an indefinite registration error.
        #[cfg(CONFIG_QCOM_TZMEM_MODE_SHMBRIDGE)]
        if !unsafe { qcom_tzmem_retains_failed_area() } {
            return Err(ENOTSUPP);
        }
        // Qcom_tzmem_alloc rounds the allocation, but pool_add_memory transfers the original
        // size to gen_pool_add_virt, so the pool is rounded in advance.
        let page_mask = bindings::PAGE_SIZE as usize - 1;
        let pool_size = size.checked_add(page_mask).ok_or(EINVAL)? & !page_mask;
        let config = PoolConfig {
            initial_size: pool_size,
            policy: POLICY_STATIC,
            increment: 0,
            max_size: 0,
        };
        // SAFETY: Config has a C layout of the current kernel and lives until it returns.
        let pool = unsafe { qcom_tzmem_pool_new(&config) };
        let pool = NonNull::new(from_err_ptr(pool)?).ok_or(ENOMEM)?;
        // SAFETY: The pool has just been created and belongs to this facility.
        let pointer = unsafe { qcom_tzmem_alloc(pool.as_ptr(), size, bindings::GFP_KERNEL) };
        let Some(pointer) = NonNull::new(pointer) else {
            // SAFETY: There is no discharge in the pool; the caller provided a dormant
            // context.
            #[cfg(not(CONFIG_QCOM_TZMEM_MODE_SHMBRIDGE))]
            unsafe {
                qcom_tzmem_pool_free(pool.as_ptr())
            };
            return Err(ENOMEM);
        };
        // SAFETY: Pointer is the beginning of actual TZMem allocation.
        let physical = unsafe { qcom_tzmem_to_phys(pointer.as_ptr()) };
        if physical == 0 {
            // SAFETY: The address hasn't yet been passed to TA; we're releasing allotment to
            // the pool.
            #[cfg(not(CONFIG_QCOM_TZMEM_MODE_SHMBRIDGE))]
            unsafe {
                qcom_tzmem_free(pointer.as_ptr());
                qcom_tzmem_pool_free(pool.as_ptr());
            }
            return Err(EIO);
        }
        Ok(Self {
            pool,
            pointer,
            physical,
            size,
        })
    }

    /// Transfer to a possible TA access state prior to transferring any address.
    ///
    /// After that, conventional destruction intentionally leaves a pool and buffer.
    pub(crate) fn expose(self) -> Exposed {
        Exposed(ManuallyDrop::new(self))
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        // In our pool with the bridge there is no confirmation of deletion: we hold both the
        // allocation and the pool until the reboot even before the transfer of the TA address.
        #[cfg(CONFIG_QCOM_TZMEM_MODE_SHMBRIDGE)]
        return;
        #[cfg(not(CONFIG_QCOM_TZMEM_MODE_SHMBRIDGE))]
        // SAFETY: This type exists only before the issuance of the TA or after an explicitly
        // confirmed completion; the allocation is released before the pool.
        unsafe {
            qcom_tzmem_free(self.pointer.as_ptr());
            qcom_tzmem_pool_free(self.pool.as_ptr());
        }
    }
}

/// The buffer is potentially available to TA: its destruction leaves a pool and memory behind.
#[must_use]
pub(crate) struct Exposed(ManuallyDrop<Buffer>);

impl Exposed {
    /// Addresses and length are only valid for a verified hardware adapter.
    ///
    /// # Safety
    /// The caller provides serialization, DMA/cache and Rust aliasing, and holds this object
    /// until all TA calls are over.
    pub(crate) unsafe fn addresses(&self) -> (*mut c_void, u64, usize) {
        (self.0.pointer.as_ptr(), self.0.physical, self.0.size)
    }

    /// Returns possession after independent confirmation of the TA stoppage.
    ///
    /// # Safety
    /// No party will no longer address or be able to address any allocation address or pool;
    /// the current context allows for subsequent sleep.
    pub(crate) unsafe fn reclaim(self) -> Buffer {
        ManuallyDrop::into_inner(self.0)
    }
}
