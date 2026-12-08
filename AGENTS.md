# TrustZone Project Rules

## Code Structure

- Write the kernel module and new transport code in Rust. Use kernel APIs and bindings generated from kernel headers. Study C implementations as evidence of behavior. Keep Android code out of the provider.
- **One entity per file.** Keep a type, its implementations, methods, and private helpers together. Give each independent type, state, resource owner, or handler with a distinct responsibility its own file.
- Group related entities into modules. Each transport has its own module. Use `mod.rs` to declare submodules and control their visibility through re-exports. If present, `lib.rs` contains only re-exports. The kernel module entry point selects and registers the transport.
- Apply clean-code and write self-documenting code. Avoid implementation comments. Put rationale, hardware details, and correctness requirements in documentation. Keep required `SAFETY` explanations next to unsafe code and preserve license notices.
- Write code identifiers, source comments, and kernel log messages in English. Keep project documentation and developer-facing explanations in English unless explicitly requested otherwise.

## Boundaries

- TrustZone is a standalone kernel module. Linux TEE provides the public userspace interface through `/dev/teeN`. The Linux TEE adapter registers operations, parses requests, and passes them to the shared model.
- The shared model owns contexts, sessions, permissions, and TA admission. Reuse the shared owner registry. The Linux TEE adapter may neither maintain a second session registry nor call SCM directly.
- The transport implements the secure-world protocol, TA loading and unloading, command exchange, QSEE memory management, and continuation after listener requests. Select the transport inside the module. Implement QSEE first and leave the project's QTEE transport as a stub for now.
- The provider implements the specific TA protocol and controls the sensor. Filesystem and other listener handlers run in userspace. Keep biometrics, sensor details, and platform user IDs out of TrustZone. The biometric platform depends only on its shared provider contract. Coordinate platform changes separately.

## Contracts and Lifecycle

- Every request is self-contained and explicitly identifies its session, command, and parameters. A session and an in-flight call each have an explicit owner. Never inherit the TA or parameters from an earlier request.
- Design asynchronous waiting on top of Linux TEE. Distinguish stopping the wait, requesting cancellation, and confirming completion. A timeout alone does not allow a retry or resource release.
- Use named types at layer boundaries. Keep protocol numbers and physical addresses inside the relevant adapter.
- Model long-running operations with named states and permitted transitions. Distinguish waiting for a listener, resuming an in-flight call, completion, and an unknown outcome. Record the failure reason for each stage.
- Check permissions before entering SCM. Snapshot input once, validate its bounds, and use the validated snapshot. Give buffers passed to the secure world a dedicated owner and explicit release conditions.
- Closing a file or reaching a client timeout does not confirm completion in the secure world. When the outcome is unknown, retain the affected resources and block new admissions until cleanup is confirmed. A local session ends when its context closes or the system reboots.

## Evidence and Verification

- For TB371FC questions, check stock binaries, the device tree from the image, and hardware measurements first. Use other kernel sources, `qseecomtee`, and the prototype to find where to look. Cite a binary address or a measurement for each established fact and mark assumptions explicitly.
- Check portable state transitions and failure paths on the host first. Rust tests may live next to the source in `<file>.tests.rs` and be included with `#[path]`. Cross-compile the kernel module on the host and keep build artifacts in a separate directory. A build verifies compatibility with the kernel API. Verify SCM and firmware behavior separately on the device.
- Run end-to-end tablet tests after the module is ready, the provider has migrated, and any necessary platform changes have been agreed and applied.
