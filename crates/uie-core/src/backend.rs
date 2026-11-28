//! Backend extension contracts, identity, and device descriptions.

#![deny(missing_docs)]

/// Reference host-memory allocation and basic CPU operations.
pub mod cpu;

use std::fmt;
use std::sync::Arc;

use crate::error::Result;
use crate::model::InferenceModel;
use crate::ops::Op;
use crate::tensor::{DataType, Shape, Tensor};

/// Stable identifier for a registered backend implementation.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
/// The wrapped string is an owned/shared diagnostic identity. No uniqueness registry
/// or global registration is created by constructing it.
pub struct BackendId(pub Arc<str>);

impl BackendId {
    /// Own/share a diagnostic name. Empty or duplicate names are not rejected.
    pub fn new(name: impl Into<Arc<str>>) -> Self {
        Self(name.into())
    }
}

impl fmt::Display for BackendId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Execution-device category; not a hardware availability check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceKind {
    /// Host CPU execution.
    Cpu,
    /// Placeholder for CUDA/ROCm/Metal/etc.
    Accelerator,
}

/// Device description returned by a backend, not an allocation or policy selector.
#[derive(Debug, Clone)]
pub struct Device {
    /// CPU or accelerator category.
    pub kind: DeviceKind,
    /// Backend-defined device ordinal, zero for the reference CPU.
    pub index: u32,
    /// Optional human-readable label, not a persistent identity.
    pub label: Option<String>,
}

impl Device {
    /// Describe the reference host CPU: index 0, label `host`.
    pub fn cpu() -> Self {
        Self {
            kind: DeviceKind::Cpu,
            index: 0,
            label: Some("host".into()),
        }
    }
}

/// Pluggable execution backend: memory, kernels, and model hydration.
pub trait Backend: Send + Sync {
    /// Backend identity used in telemetry; no global registry lookup is implied.
    fn id(&self) -> BackendId;

    /// Describe the active device; this is not an availability or admission probe.
    fn device(&self) -> Device;

    /// Allocate owned tensor storage for the supplied dtype/shape.
    ///
    /// Implementations validate supported layouts and report allocation/shape errors.
    /// Calls may allocate or block; the reference CPU backend allocates host zeros.
    fn allocate(&self, dtype: DataType, shape: Shape) -> Result<Tensor>;

    /// Execute an operation using positional tensors, replacing output values as needed.
    ///
    /// Implementations own arity/dtype/shape validation and synchronize shared
    /// state (`Send + Sync`). Success need not be asynchronous or parallel.
    /// The CPU backend supports Noop and U8/F32 Fill only; unsupported
    /// operations return an error. A failure need not roll back output mutations.
    fn execute(&self, op: &Op, inputs: &[Tensor], outputs: &mut [Tensor]) -> Result<()>;

    /// Optional graph-model hook, separate from [`crate::InferenceRuntime::load_model`].
    ///
    /// The default always returns [`crate::Error::UnsupportedOp`]. Supplying a
    /// loader does not make this a complete local-path loading API: there is no
    /// path argument. Use runtime/model loaders for executor-based inference.
    fn load_model(
        &self,
        loader: &dyn crate::model::ModelLoader,
    ) -> Result<Box<dyn InferenceModel>> {
        let _ = loader;
        Err(crate::error::Error::UnsupportedOp(
            "load_model not implemented for this backend".into(),
        ))
    }
}
