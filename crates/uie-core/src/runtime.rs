//! Synchronous runtime and named tensor arenas.

#![deny(missing_docs)]

use std::collections::HashMap;
use std::path::Path;

use tracing::{debug, instrument};

use crate::backend::{Backend, Device};
use crate::error::{Error, Result};
use crate::infer::InferOutcome;
use crate::model::{InferenceExecutor, InferenceModel, ModelLoader, ModelLoaderRegistry};
use crate::ops::{Op, OpKind};
use crate::tensor::{DataType, Shape, Tensor};
use uie_telemetry::ExecutionRecorder;

/// Reserved session configuration.
///
/// The current [`InferenceRuntime::create_session`] does not consume this type;
/// setting `device` here does not select or change a runtime backend.
#[derive(Debug, Clone, Default)]
pub struct SessionConfig {
    /// Reserved device preference; currently unused by session creation.
    pub device: Option<Device>,
}

/// Ordered scaffold operations, distinct from end-to-end model executors.
#[derive(Debug, Clone, Default)]
pub struct ExecutionPlan {
    /// Operations visited sequentially by [`InferenceRuntime::run_model`].
    pub ops: Vec<Op>,
}

/// Owns backend reference and tensor arena for one inference session.
///
/// See the crate's [lifetime example](crate#runtime-executor-and-session-lifetimes)
/// for the compiler-enforced borrow boundary. A session can survive multiple
/// inference calls, but it does not own or isolate executor completion state.
pub struct Session<'a> {
    backend: &'a dyn Backend,
    tensors: HashMap<String, Tensor>,
}

impl<'a> Session<'a> {
    /// Borrow a backend and create an empty tensor arena.
    ///
    /// The session cannot outlive the backend. It does not own model completion state.
    pub fn new(backend: &'a dyn Backend) -> Self {
        Self {
            backend,
            tensors: HashMap::new(),
        }
    }

    /// Own a tensor under a name, replacing any previous value without validation.
    pub fn bind(&mut self, name: impl Into<String>, tensor: Tensor) {
        self.tensors.insert(name.into(), tensor);
    }

    /// Borrow a bound tensor, or return `None` if the name is absent.
    pub fn get(&self, name: &str) -> Option<&Tensor> {
        self.tensors.get(name)
    }

    /// Remove and return a tensor; subsequent lookup returns `None`.
    pub fn take(&mut self, name: &str) -> Option<Tensor> {
        self.tensors.remove(name)
    }

    /// Allocate through this session's backend and bind on success.
    ///
    /// An existing value is replaced only after allocation succeeds.
    ///
    /// # Errors
    ///
    /// Propagates backend allocation/shape errors. Memory allocation may panic.
    pub fn allocate(
        &mut self,
        name: impl Into<String>,
        dtype: DataType,
        shape: Shape,
    ) -> Result<()> {
        let t = self.backend.allocate(dtype, shape)?;
        self.tensors.insert(name.into(), t);
        Ok(())
    }
}

/// Synchronous inference coordinator owning a backend and ordered loaders.
///
/// Construction does not register loaders or impose memory limits. Host applications
/// resolve loaders and budgets through their `uie-iv` composition root.
/// Each call needs an exclusively borrowed [`Session`]; model-internal mutable
/// completion state belongs to the executor, not the session tensor arena.
pub struct InferenceRuntime {
    backend: Box<dyn Backend>,
    loaders: ModelLoaderRegistry,
}

impl InferenceRuntime {
    /// Own a backend and create an empty loader registry; no I/O is performed.
    pub fn new(backend: Box<dyn Backend>) -> Self {
        Self {
            backend,
            loaders: ModelLoaderRegistry::new(),
        }
    }

    /// Append a loader and return the runtime for builder-style configuration.
    pub fn with_loader(mut self, loader: Box<dyn ModelLoader>) -> Self {
        self.loaders.register(loader);
        self
    }

    /// Append a loader. First matching registration wins without fallback.
    pub fn register_loader(&mut self, loader: Box<dyn ModelLoader>) {
        self.loaders.register(loader);
    }

    /// Borrow the active backend without transferring ownership.
    pub fn backend(&self) -> &dyn Backend {
        self.backend.as_ref()
    }

    /// Create an empty tensor arena borrowing this runtime's backend.
    ///
    /// This does not reset an executor's kept completion context or reserve memory.
    pub fn create_session(&self) -> Session<'_> {
        Session::new(self.backend.as_ref())
    }

    /// Load a model through the ordered registry; the caller owns the executor.
    ///
    /// This may block, perform file I/O, and allocate. The runtime does not impose
    /// a residency budget; use an admitting host/loader when bounds are required.
    ///
    /// # Errors
    ///
    /// Propagates [`ModelLoaderRegistry::load`] errors.
    pub fn load_model(&self, path: &Path) -> Result<Box<dyn InferenceExecutor>> {
        self.loaders.load(path, self.backend.as_ref())
    }

    /// Run an executor, bind named outputs, and finish one trace.
    ///
    /// Arguments are: the borrowed loaded `model`, positional borrowed `inputs`,
    /// an exclusively borrowed output `session`, and an owned per-run `recorder`.
    /// Success returns owned outputs plus a finished trace; output clones bound in
    /// `session` share the tensors' immutable byte storage. Prefer a fresh recorder
    /// with a unique run id for each call. Execution is blocking with no timeout.
    ///
    /// # Validation and failures
    ///
    /// Only input **count** is checked centrally. Dtype, shape, output cardinality,
    /// and output layout checks belong to the executor and are not yet uniformly
    /// enforced. Output names bind positionally and replace existing session slots.
    /// Do not treat a successful return as proof that arbitrary model output is valid.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Runtime`] for wrong input count; propagates executor errors.
    /// On failure this path does not return a trace or call recorder `finish`, and
    /// executor-internal state may have changed. Failed runs are not transactional.
    /// Call [`InferenceExecutor::release_inference_state`] at logical session end
    /// for stateful models; dropping the tensor arena alone does not release it.
    #[instrument(skip(self, model, inputs, session, recorder), fields(backend = %self.backend.id()))]
    pub fn infer(
        &self,
        model: &dyn InferenceExecutor,
        inputs: &[Tensor],
        session: &mut Session<'_>,
        recorder: ExecutionRecorder,
    ) -> Result<InferOutcome> {
        crate::infer::run_infer_with_trace(self.backend.as_ref(), model, inputs, session, recorder)
    }

    /// Alias for [`Self::infer`] with identical behavior, errors, and ownership.
    ///
    /// Both methods always return a trace on success; this is not a separate mode.
    #[instrument(skip(self, model, inputs, session, recorder), fields(backend = %self.backend.id()))]
    pub fn infer_with_trace(
        &self,
        model: &dyn InferenceExecutor,
        inputs: &[Tensor],
        session: &mut Session<'_>,
        recorder: ExecutionRecorder,
    ) -> Result<InferOutcome> {
        self.infer(model, inputs, session, recorder)
    }

    /// Run an experimental scaffold plan, stopping at the first failed operation.
    ///
    /// Only `Noop` is accepted by this path today. Use [`Self::infer`] for loaded
    /// models. Earlier operations are not rolled back if a later operation fails.
    ///
    /// # Errors
    ///
    /// Propagates [`Self::run_op`] errors.
    #[instrument(skip(self, model, session), fields(backend = %self.backend.id()))]
    pub fn run_model(&self, model: &dyn InferenceModel, session: &mut Session<'_>) -> Result<()> {
        let plan = model.plan();
        debug!(ops = plan.ops.len(), "executing plan");
        for op in &plan.ops {
            self.run_op(op, session)?;
        }
        Ok(())
    }

    /// Execute a scaffold operation. The session is currently unused.
    ///
    /// # Errors
    ///
    /// Returns [`Error::UnsupportedOp`] for every operation other than `Noop`,
    /// including `Fill`, even if the backend supports direct execution of it.
    pub fn run_op(&self, op: &Op, _session: &mut Session<'_>) -> Result<()> {
        match &op.kind {
            OpKind::Noop => Ok(()),
            OpKind::Fill { .. } | OpKind::MapUnary { .. } | OpKind::Custom { .. } => {
                Err(Error::UnsupportedOp(format!(
                    "op `{}` requires explicit I/O binding in this scaffold",
                    op.name
                )))
            }
        }
    }
}
