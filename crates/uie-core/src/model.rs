//! Model descriptors, loader extensions, and executor contracts.

#![deny(missing_docs)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::backend::Backend;
use crate::error::{Error, Result};
use crate::ops::Op;
use crate::resource::InferenceStateBudget;
use crate::runtime::ExecutionPlan;
use crate::tensor::{DataType, Shape, Tensor};
use uie_telemetry::ExecutionRecorder;

/// Descriptive loader metadata, not a unique content identity.
///
/// `name` can be a display label; do not use it as an embedding-space revision.
#[derive(Debug, Clone, Default)]
pub struct ModelMetadata {
    /// Human-readable model name chosen by the loader.
    pub name: String,
    /// Loader format label, such as `stub`, `onnx`, or `gguf`.
    pub format: String,
    /// Reported operation count; zero can mean unknown, not an empty network.
    pub ops: usize,
}

/// One positional input/output contract advertised by an executor.
///
/// Names label session slots; tensor slices are still passed in declared order.
/// Some loaders use placeholder dimensions: consult the loader for dynamic shapes.
#[derive(Debug, Clone)]
pub struct IoSpec {
    /// Slot name used when binding runtime outputs.
    pub name: String,
    /// Advertised dimensions; not a runtime-wide shape validation guarantee.
    pub shape: Shape,
    /// Expected scalar element representation.
    pub dtype: DataType,
}

/// End-to-end inference (ONNX, GGUF, etc.).
///
/// # Minimal extension example
///
/// A provider validates its own tensor layout and records work even when called
/// directly, without the runtime. This identity executor has one U8 slot:
///
/// ```
/// use uie_core::{DataType, Error, InferenceExecutor, IoSpec, ModelMetadata, Shape, Tensor};
/// use uie_core::telemetry::{ComputeDevice, ExecutionRecorder};
///
/// struct Identity { metadata: ModelMetadata, slots: Vec<IoSpec> }
/// impl InferenceExecutor for Identity {
///     fn metadata(&self) -> &ModelMetadata { &self.metadata }
///     fn inputs(&self) -> &[IoSpec] { &self.slots }
///     fn outputs(&self) -> &[IoSpec] { &self.slots }
///     fn infer(&self, inputs: &[Tensor], rec: &mut ExecutionRecorder)
///         -> uie_core::Result<Vec<Tensor>>
///     {
///         rec.phase("identity", ComputeDevice::Cpu, || {
///             if inputs.len() != 1 || inputs[0].dtype() != DataType::U8
///                 || inputs[0].shape().dims() != [1]
///             {
///                 return Err(Error::Runtime("expected one U8 tensor of shape [1]".into()));
///             }
///             Ok(vec![inputs[0].clone()])
///         })
///     }
/// }
/// let model = Identity {
///     metadata: ModelMetadata { name: "identity".into(), format: "example".into(), ops: 1 },
///     slots: vec![IoSpec { name: "value".into(), shape: Shape::new([1]), dtype: DataType::U8 }],
/// };
/// let input = Tensor::from_bytes(DataType::U8, Shape::new([1]), vec![42])?;
/// let mut rec = ExecutionRecorder::new("extension-example");
/// assert_eq!(model.infer(&[input], &mut rec)?[0].as_bytes(), &[42]);
/// assert_eq!(rec.finish().phases[0].name, "identity");
/// # Ok::<(), Error>(())
/// ```
pub trait InferenceExecutor: Send + Sync {
    /// Borrow metadata for the lifetime of this executor.
    fn metadata(&self) -> &ModelMetadata;

    /// Input slots in positional call order.
    ///
    /// Implementations must validate the actual tensors they receive; the runtime
    /// currently validates only the number of inputs.
    fn inputs(&self) -> &[IoSpec];

    /// Output slots in positional result order.
    ///
    /// Return one correctly typed/shaped tensor per slot. The runtime does not yet
    /// enforce this invariant; consumers must not infer validation from success.
    fn outputs(&self) -> &[IoSpec];

    /// Execute a synchronous, blocking inference call.
    ///
    /// `inputs` are borrowed in [`Self::inputs`] order. Return owned tensors in
    /// [`Self::outputs`] order. Record applicable execution phases on `telemetry`;
    /// do not finish the caller's recorder. On failure return [`Error`] rather than
    /// substitute placeholder output. An error need not roll back executor state.
    ///
    /// # Concurrency and lifecycle
    ///
    /// The trait is `Send + Sync`, so implementations must synchronize internal
    /// mutable state. This does not guarantee parallel execution or independent
    /// conversations on one shared executor. Stateful callers must serialize turns
    /// and call [`Self::release_inference_state`] when their logical session ends.
    ///
    /// # Errors
    ///
    /// Reject unsupported counts, dtypes, shapes, and invalid model inputs in the
    /// implementation. Backend, model, I/O, and budget failures propagate through
    /// [`Result`]. No cancellation or deadline parameter is currently available.
    fn infer(&self, inputs: &[Tensor], telemetry: &mut ExecutionRecorder) -> Result<Vec<Tensor>>;

    /// Drop a kept completion context and release its state admission (US-037, US-038).
    ///
    /// Called when a Unix connection or in-process channel ends. Executors that
    /// do not keep a context use the default.
    fn release_inference_state(&self) {}
}

/// Graph / op-plan representation (scaffold path).
pub trait InferenceModel: Send + Sync {
    /// Borrow descriptive metadata for this experimental graph model.
    fn metadata(&self) -> &ModelMetadata;

    /// Borrow the scaffold operation plan; this is separate from executor inference.
    fn plan(&self) -> &ExecutionPlan;
}

/// Pluggable model loading (ONNX, GGUF, custom JSON, etc.).
pub trait ModelLoader: Send + Sync {
    /// Format label for diagnostics; it is not a content hash or version negotiation.
    fn format_id(&self) -> &str;

    /// Probe whether this loader claims a local path.
    ///
    /// A positive answer selects this loader; it does not guarantee loading succeeds.
    /// Keep probes cheap and avoid model downloads.
    fn can_load(&self, path: &Path) -> bool;

    /// Load a local model and return its owned executor.
    ///
    /// The backend is borrowed only during this call. The returned executor cannot
    /// borrow it through this signature; implementations own their loaded resources.
    /// Loading may read files, allocate significant memory, and block.
    ///
    /// # Errors
    ///
    /// Return [`Error::ModelLoad`] or a more specific error for missing/invalid
    /// weights, unsupported configuration, or failed resource admission. A claiming
    /// loader's error is final: the registry will not try later loaders.
    fn load(&self, path: &Path, backend: &dyn Backend) -> Result<Box<dyn InferenceExecutor>>;

    /// Composition root stamps the injected context budget before the loader is shared (US-038).
    ///
    /// The default discards it. A loader that supports retained generation state
    /// must override this method and propagate the provider to its executors.
    /// Calling this method alone does not prove that admission is enforced.
    fn bind_inference_state_budget(&mut self, budget: Arc<dyn InferenceStateBudget>) {
        let _ = budget;
    }
}

/// In-memory model built from an execution plan (scaffold default).
pub struct PlanModel {
    metadata: ModelMetadata,
    plan: ExecutionPlan,
}

impl PlanModel {
    /// Own metadata and a scaffold plan without loading weights.
    pub fn new(metadata: ModelMetadata, plan: ExecutionPlan) -> Self {
        Self { metadata, plan }
    }
}

impl InferenceModel for PlanModel {
    fn metadata(&self) -> &ModelMetadata {
        &self.metadata
    }

    fn plan(&self) -> &ExecutionPlan {
        &self.plan
    }
}

/// Descriptor for a model on disk (used by loaders and CLI).
#[derive(Debug, Clone)]
pub struct ModelSource {
    /// Local model file or bundle directory; interpretation belongs to the loader.
    pub path: PathBuf,
    /// Optional descriptive hint; the registry does not consume this descriptor.
    pub format_hint: Option<String>,
}

impl ModelSource {
    /// Store a path without checking existence and leave the format hint unset.
    pub fn from_path(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            format_hint: None,
        }
    }
}

/// Ordered list of ops with named tensor slots.
#[derive(Debug, Clone, Default)]
pub struct Graph {
    /// Named graph input slots (scaffold metadata).
    pub inputs: Vec<String>,
    /// Named graph output slots (scaffold metadata).
    pub outputs: Vec<String>,
    /// Operations in their execution order.
    pub ops: Vec<Op>,
}

impl Graph {
    /// Clone operations into a plan; graph input/output names are not propagated.
    pub fn to_plan(&self) -> ExecutionPlan {
        ExecutionPlan {
            ops: self.ops.clone(),
        }
    }
}

/// Loader registry: pick the first loader that recognizes the path.
///
/// # Selection is final, even on loading failure
///
/// Register specific loaders before broad probes. A claimed path's failure is
/// propagated, not hidden by a later loader. This example requires no files:
///
/// ```
/// use std::path::Path;
/// use uie_core::{Backend, CpuBackend, Error, InferenceExecutor, ModelLoader, ModelLoaderRegistry};
/// struct ClaimedButInvalid;
/// impl ModelLoader for ClaimedButInvalid {
///     fn format_id(&self) -> &str { "example-invalid" }
///     fn can_load(&self, _: &Path) -> bool { true }
///     fn load(&self, _: &Path, _: &dyn Backend) -> uie_core::Result<Box<dyn InferenceExecutor>> {
///         Err(Error::ModelLoad("invalid example weights".into()))
///     }
/// }
/// struct MustNotRun;
/// impl ModelLoader for MustNotRun {
///     fn format_id(&self) -> &str { "example-fallback" }
///     fn can_load(&self, _: &Path) -> bool { true }
///     fn load(&self, _: &Path, _: &dyn Backend) -> uie_core::Result<Box<dyn InferenceExecutor>> {
///         panic!("fallback must not hide a claimed load failure")
///     }
/// }
/// let mut registry = ModelLoaderRegistry::new();
/// registry.register(Box::new(ClaimedButInvalid));
/// registry.register(Box::new(MustNotRun));
/// let result = registry.load(Path::new("not-read.example"), &CpuBackend::new());
/// assert!(matches!(result, Err(Error::ModelLoad(message)) if message == "invalid example weights"));
/// ```
#[derive(Default)]
pub struct ModelLoaderRegistry {
    loaders: Vec<Box<dyn ModelLoader>>,
}

impl ModelLoaderRegistry {
    /// Create an empty registry. Loading fails until a loader is registered.
    pub fn new() -> Self {
        Self::default()
    }

    /// Append an owned loader. Earlier registrations have selection priority.
    pub fn register(&mut self, loader: Box<dyn ModelLoader>) {
        self.loaders.push(loader);
    }

    /// Load using the first matching loader, preserving its result.
    ///
    /// # Errors
    ///
    /// Returns [`Error::ModelLoad`] when no loader claims the path; otherwise
    /// propagates the first matching loader's error without fallback.
    pub fn load(&self, path: &Path, backend: &dyn Backend) -> Result<Box<dyn InferenceExecutor>> {
        for loader in &self.loaders {
            if loader.can_load(path) {
                return loader.load(path, backend);
            }
        }
        Err(Error::ModelLoad(format!(
            "no loader registered for {}",
            path.display()
        )))
    }
}
