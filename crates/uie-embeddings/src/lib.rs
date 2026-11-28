//! In-process **text → embedding** library for host binaries (US-033).
//!
//! Contract: [text embeddings requirements](https://github.com/rl337/spiro/blob/main/docs/requirements/text-embeddings.md).
//! CI ships [`StubTextEmbedder`]; live sentence-transformer weights are a later enablement.
//! The stub validates integration behavior; it is not semantic retrieval quality.
//!
//! ```
//! use uie_embeddings::{StubTextEmbedder, TextEmbedder, STUB_DIMENSIONS, STUB_MODEL_ID};
//! use uie_telemetry::ExecutionRecorder;
//!
//! let embedder = StubTextEmbedder::with_defaults();
//! let mut recorder = ExecutionRecorder::new("embed-example");
//! let vectors = embedder.embed(&["one chunk".into()], &mut recorder)?;
//! assert_eq!(embedder.model_id(), STUB_MODEL_ID);
//! assert_eq!(vectors[0].len(), STUB_DIMENSIONS);
//! assert!(!recorder.finish().phases.is_empty());
//! # Ok::<(), uie_core::Error>(())
//! ```

mod assert;
mod config;
mod stub;
mod telemetry;
mod traits;

pub use assert::assert_embed_telemetry;
pub use config::TextEmbedderConfig;
pub use stub::{StubTextEmbedder, STUB_DIMENSIONS, STUB_MODEL_ID};
pub use telemetry::{PHASE_EMBED_ENCODE, PHASE_EMBED_VALIDATE};
pub use traits::TextEmbedder;
