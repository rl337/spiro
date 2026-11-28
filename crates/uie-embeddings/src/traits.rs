//! String-facing extension contract for embedding providers.

#![deny(missing_docs)]

use uie_core::error::Result;
use uie_telemetry::ExecutionRecorder;

/// Host-facing embedder: UTF-8 strings in, L2-normalized equal-length vectors out.
///
/// Implementations own tokenization, pooling, normalization, and any internal
/// synchronization. `Send + Sync` permits sharing but does not promise parallel
/// execution. Calls block, have no cancellation parameter, and must not download
/// weights or call back into the host. Bind configuration in a `uie-iv` module.
/// A live provider must document truncation and a model identity that changes
/// with the weights/tokenizer/pooling policy. Only a CI stub ships at present.
pub trait TextEmbedder: Send + Sync {
    /// Stable embedding-space identity; store it alongside vectors.
    ///
    /// Do not compare vectors from different identities. The shipped stub uses
    /// `uie-stub-text-embed-v1`, never a real BGE/MiniLM model identifier.
    fn model_id(&self) -> &str;
    /// Nonzero number of `f32` values in every successful output vector.
    fn dimensions(&self) -> usize;

    /// Embed an ordered batch. Empty input → empty output (no network / no encode phase work).
    /// On any failure, no vectors are returned (EMB-05).
    ///
    /// `texts` are borrowed and results preserve their order. Every vector must
    /// have [`Self::dimensions`] entries and unit L2 norm. Use a recorder for this
    /// call and finish it after `embed`; implementations append phases without
    /// consuming it. Failure does not roll back phases already appended.
    ///
    /// # Errors
    ///
    /// Return a core error on encoding/validation failures, never substitute
    /// zeros or a stub for a failed live model. The shipped stub accepts at most
    /// 64 strings and rejects any string over 1,000,000 UTF-8 bytes. It keeps the
    /// first `max_chars.max(1)` Unicode scalar values of each accepted input;
    /// default `max_chars` is 1200. Empty/whitespace text still gets a unit vector.
    fn embed(&self, texts: &[String], telemetry: &mut ExecutionRecorder) -> Result<Vec<Vec<f32>>>;
}
