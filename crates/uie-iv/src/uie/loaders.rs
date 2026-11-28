//! Model loader sets — stub vs live wired through DI, not `#[cfg]` in tests.

use uie_core::model::ModelLoader;
use uie_stub_models::StubModelLoader;

use crate::uie::profile::ServeLoaderMode;

/// Factory for fresh ordered loader chains.
///
/// The injector shares this provider through `Arc` but requests fresh loader
/// objects on each [`crate::Injector::loaders`] call. It then stamps the injected
/// inference-state budget onto those loaders. Provider cloning is not model loading.
pub trait ModelLoaderSet: Send + Sync {
    /// Diagnostic identity of the provider, not a model/content identity.
    fn id(&self) -> &'static str;
    /// Create owned loaders in first-match selection order.
    ///
    /// This method cannot report initialization failure. Validate any fallible
    /// provider setup before installing its module, and defer model-specific
    /// loading failures to [`ModelLoader::load`]. No model is loaded by this factory.
    fn loaders(&self) -> Vec<Box<dyn ModelLoader>>;
}

/// Factory containing exactly one deterministic stub loader; no weights needed.
#[derive(Debug, Default, Clone, Copy)]
pub struct StubOnlyLoaderSet;

impl ModelLoaderSet for StubOnlyLoaderSet {
    fn id(&self) -> &'static str {
        "stub-only"
    }

    fn loaders(&self) -> Vec<Box<dyn ModelLoader>> {
        vec![Box::new(StubModelLoader)]
    }
}

/// Stub-first chain with optional ONNX, GGUF, and SafeTensors loaders.
///
/// The live profile alone does not enable Cargo features: `live-onnx`, `gguf`,
/// and `safetensors` independently add their implementation. With no features
/// this is still just the stub loader. Embedding-provider binding is separate.
#[derive(Debug, Default, Clone, Copy)]
pub struct LiveLoaderSet;

impl ModelLoaderSet for LiveLoaderSet {
    fn id(&self) -> &'static str {
        "live-chain"
    }

    fn loaders(&self) -> Vec<Box<dyn ModelLoader>> {
        #[allow(unused_mut)]
        let mut chain: Vec<Box<dyn ModelLoader>> = vec![Box::new(StubModelLoader)];
        #[cfg(feature = "live-onnx")]
        {
            chain.push(Box::new(uie_loader_onnx::OnnxModelLoader::new()));
        }
        #[cfg(feature = "gguf")]
        {
            chain.push(Box::new(uie_loader_gguf::GgufModelLoader::default()));
        }
        #[cfg(feature = "safetensors")]
        {
            chain.push(Box::new(uie_loader_safetensors::SafetensorsModelLoader));
        }
        chain
    }
}

/// Select a loader provider without reading environment or loading weights.
///
/// Use [`ServeLoaderMode::StubOnly`] for deterministic fixtures. `Live` adds
/// only loaders actually compiled into this crate.
pub fn loader_set_for_serve(mode: ServeLoaderMode) -> Box<dyn ModelLoaderSet> {
    match mode {
        ServeLoaderMode::StubOnly => Box::new(StubOnlyLoaderSet),
        ServeLoaderMode::Live => Box::new(LiveLoaderSet),
    }
}
