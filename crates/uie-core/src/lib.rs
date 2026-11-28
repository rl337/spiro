#![doc = concat!(
    include_str!("../README.md"),
    "\n# Worked example: Load and execute a custom model\n\n```rust\n",
    include_str!("../examples/identity.rs"),
    "\n```\n",
)]
#![doc(test(attr(deny(warnings))))]

/// Experimental accelerator selection/probes and deterministic test backends.
pub mod accelerator;
/// Backend extension contracts, device descriptions, and the reference CPU.
pub mod backend;
/// CPU capability dispatch policy and deterministic probes.
pub mod capability;
/// Low-level kept-completion cache/admission helpers; not a tensor Session.
pub mod completion_session;
/// Structured execution/loading/admission errors and the shared result alias.
pub mod error;
/// Successful inference outcomes and runtime execution plumbing.
pub mod infer;
/// Model metadata, positional I/O, loader registry, and executor extensions.
pub mod model;
/// Experimental graph-operation descriptors.
pub mod ops;
/// Explicit weight/context admission contracts and deterministic test providers.
pub mod resource;
/// Runtime ownership, model loading, and named tensor arenas.
pub mod runtime;
/// Contiguous immutable bytes, dimensions, scalar types, and borrowed views.
pub mod tensor;

/// Execution recorder/trace types reexported from `uie-telemetry`.
pub mod telemetry {
    pub use uie_telemetry::*;
}

pub use accelerator::{
    backend_for_choice, require_accelerator, select_accelerator, select_accelerator_traced,
    AcceleratorChoice, AcceleratorEvent, AcceleratorKind, AcceleratorProbe, FakeAcceleratorProbe,
    StubAcceleratorBackend,
};
pub use backend::cpu::CpuBackend;
pub use backend::{Backend, BackendId, Device, DeviceKind};
pub use capability::{
    fill_f32_dispatch, fill_f32_scalar, require_feature, select_kernel, select_kernel_traced,
    CapabilityEvent, CapabilityProbe, CpuFeature, DispatchDecision, FakeCapabilityProbe,
    KernelPath,
};
pub use completion_session::{
    begin_turn, commit_cold, commit_warm, prefix_reuse, release_held, HeldCompletion, PrefixReuse,
    TurnStart,
};
pub use error::{Error, Result};
pub use infer::InferOutcome;
pub use model::{
    InferenceExecutor, InferenceModel, IoSpec, ModelLoader, ModelLoaderRegistry, ModelMetadata,
};
pub use ops::{Op, OpKind};
pub use resource::{
    resolve_context_n_ctx, AdmissionEvent, ContextRequest, EstimateConfidence,
    FakeInferenceStateBudget, FakeMemoryBudget, InferenceStateBudget, MemoryBudget, MemoryEstimate,
    Reservation, StateAdmission, StateEvent, UnlimitedInferenceStateBudget, UnlimitedMemoryBudget,
};
pub use runtime::{ExecutionPlan, InferenceRuntime, Session, SessionConfig};
pub use tensor::{DataType, Shape, Tensor, TensorView};
