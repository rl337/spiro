use std::path::Path;
use std::sync::Arc;

use tracing::info;
use uie_core::backend::Backend;
use uie_core::error::Result;
use uie_core::model::{InferenceExecutor, ModelLoader};
use uie_core::resource::{InferenceStateBudget, UnlimitedInferenceStateBudget};

use crate::model::GgufLlmExecutor;

pub struct GgufModelLoader {
    pub max_new_tokens: usize,
    state_budget: Arc<dyn InferenceStateBudget>,
}

impl GgufModelLoader {
    pub fn new() -> Self {
        Self {
            max_new_tokens: 64,
            state_budget: Arc::new(UnlimitedInferenceStateBudget),
        }
    }

    pub fn with_max_new_tokens(mut self, n: usize) -> Self {
        self.max_new_tokens = n;
        self
    }
}

impl Default for GgufModelLoader {
    fn default() -> Self {
        Self::new()
    }
}

impl ModelLoader for GgufModelLoader {
    fn format_id(&self) -> &str {
        "gguf"
    }

    fn can_load(&self, path: &Path) -> bool {
        path.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("gguf"))
    }

    fn load(&self, path: &Path, backend: &dyn Backend) -> Result<Box<dyn InferenceExecutor>> {
        let _ = backend;
        info!(path = %path.display(), "loading GGUF LLM");
        let exec =
            GgufLlmExecutor::from_path(path, self.max_new_tokens, Arc::clone(&self.state_budget))?;
        Ok(Box::new(exec))
    }

    fn bind_inference_state_budget(&mut self, budget: Arc<dyn InferenceStateBudget>) {
        self.state_budget = budget;
    }
}
