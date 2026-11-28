//! Configuration owned by an embedding provider.

#![deny(missing_docs)]

use std::path::PathBuf;

/// Operator knobs owned by the embedder injectable (EMB-08 / DI-01).
#[derive(Debug, Clone)]
pub struct TextEmbedderConfig {
    /// Bundle directory (weights + tokenizer). Unused by the CI stub.
    pub model_dir: Option<PathBuf>,
    /// Expected output dimension; stub must match, live load must match.
    pub expected_dimensions: usize,
    /// Intra-op thread hint (default 2); unused and unvalidated by the current stub.
    pub threads: usize,
    /// Stub keeps the first N Unicode scalar values (default 1200, zero acts as 1).
    ///
    /// This is not a token limit. A future live provider must document its own
    /// token-window rule rather than assuming this hint guarantees model fit.
    pub max_chars: usize,
}

impl Default for TextEmbedderConfig {
    fn default() -> Self {
        Self {
            model_dir: None,
            expected_dimensions: crate::stub::STUB_DIMENSIONS,
            threads: 2,
            max_chars: 1200,
        }
    }
}

impl TextEmbedderConfig {
    /// Stub-only config (no weight directory).
    pub fn stub() -> Self {
        Self::default()
    }
}
