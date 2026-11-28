//! Structured core errors and the shared result alias.

#![deny(missing_docs)]

use std::fmt;

/// Structured in-process failures. Match variants rather than parsing display text.
///
/// IPC v1 erases these variants into a human-readable message. No blanket retry
/// policy applies: loading/configuration errors need corrective action, and a
/// runtime failure may have mutated executor state. This enum is pre-1.0.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Tensor dimensions, buffer size, UTF-8, or serialized dtype is invalid.
    #[error("invalid shape: {0}")]
    InvalidShape(String),

    /// A typed operation received a different scalar type.
    #[error("dtype mismatch: expected {expected:?}, got {got:?}")]
    DtypeMismatch {
        /// Scalar type required by the operation.
        expected: super::tensor::DataType,
        /// Scalar type actually received.
        got: super::tensor::DataType,
    },

    /// Backend-specific execution/allocation failure.
    #[error("backend error ({backend}): {message}")]
    Backend {
        /// Backend reporting the failure.
        backend: super::backend::BackendId,
        /// Human-readable diagnostic; not a stable machine-readable error code.
        message: String,
    },

    /// No loader matched, or loading/configuration of the selected model failed.
    #[error("model load failed: {0}")]
    ModelLoad(String),

    /// Requested operation is unavailable on this code path/backend.
    #[error("unsupported operation: {0}")]
    UnsupportedOp(String),

    /// Inference validation or execution failed; details are diagnostic text.
    #[error("runtime: {0}")]
    Runtime(String),

    /// Filesystem, transport, framing, or JSON failure wrapped as diagnostic text.
    #[error("io: {0}")]
    Io(String),

    /// Model admission refused by a [memory budget](crate::resource::MemoryBudget) (US-025).
    #[error(
        "admission rejected: need {estimate_bytes} bytes, remaining {remaining_bytes} ({budget_source}): {reason}"
    )]
    AdmissionRejected {
        /// Requested weight/residency estimate in bytes.
        estimate_bytes: u64,
        /// Provider-reported capacity still available, in bytes.
        remaining_bytes: u64,
        /// Diagnostic identity of the budget provider.
        budget_source: String,
        /// Provider/executor diagnostic explaining refusal or negotiation.
        reason: String,
    },

    /// Context / KV state refused by an [inference state budget](crate::resource::InferenceStateBudget) (US-027).
    #[error(
        "state budget rejected: prompt {prompt_tokens} + new {max_new_tokens} exceeds limit {limit_tokens}: {reason}"
    )]
    StateBudgetRejected {
        /// Number of prompt tokens requested.
        prompt_tokens: u32,
        /// Requested generation-token allowance.
        max_new_tokens: u32,
        /// Provider-reported context-span limit in tokens.
        limit_tokens: u32,
        /// Provider/executor diagnostic explaining refusal or negotiation.
        reason: String,
    },

    /// Budget offered a shorter `n_ctx` — caller must re-request; never silent truncate (US-027).
    #[error(
        "state budget negotiate: requested span {requested} offered n_ctx {offered_n_ctx}: {reason}"
    )]
    StateBudgetNegotiate {
        /// Requested total prompt-plus-generation token span.
        requested: u32,
        /// Offered context size in tokens; the caller must explicitly re-request.
        offered_n_ctx: u32,
        /// Provider/executor diagnostic explaining refusal or negotiation.
        reason: String,
    },
}

/// Common result type for core, loaders, embeddings, and transports.
pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    /// Build a backend failure from an identity and diagnostic message.
    pub fn backend<B: fmt::Display>(backend: B, message: impl Into<String>) -> Self {
        Self::Backend {
            backend: super::backend::BackendId::new(backend.to_string()),
            message: message.into(),
        }
    }
}
