//! Built object graph (pyiv ``Injector``).

use std::sync::Arc;

use uie_core::accelerator::{AcceleratorProbe, FakeAcceleratorProbe};
use uie_core::model::ModelLoader;
use uie_core::resource::{
    InferenceStateBudget, MemoryBudget, UnlimitedInferenceStateBudget, UnlimitedMemoryBudget,
};
use uie_embeddings::{StubTextEmbedder, TextEmbedder};

use crate::binder::Binder;
use crate::error::IvError;
use crate::key::Key;
use crate::module::{install_modules, Module};
use crate::registry::Registry;
use crate::uie::loaders::ModelLoaderSet;
use crate::uie::profile::AcceptanceProfile;

/// Resolved host dependencies. Clones share providers through `Arc`.
///
/// Requires a profile and loader set. Other bindings default to unlimited memory
/// and context budgets, an empty accelerator probe, and a CI stub embedder.
/// Selecting live loaders alone never selects a live embedder.
#[derive(Clone)]
pub struct Injector {
    bindings: Arc<Registry>,
}

impl Injector {
    /// Install modules in order, then resolve required dependencies.
    ///
    /// Returns [`IvError::Unbound`] if profile or loader set is absent. Module
    /// installation is infallible by signature: built-in modules may discard duplicate
    /// binding errors. Use `Binder::override_*` intentionally in later modules.
    /// Construction does not itself load weights or start a network service.
    pub fn from_modules(modules: &[&dyn Module]) -> Result<Self, IvError> {
        let mut binder = Binder::default();
        install_modules(modules, &mut binder);
        Self::from_binder(binder)
    }

    /// Consume a binder and resolve dependencies with documented defaults.
    ///
    /// # Errors
    ///
    /// Returns [`IvError::Unbound`] for missing profile/loader set. Optional bindings
    /// are defaulted, so successful construction does not prove a bounded/live setup.
    pub fn from_binder(mut binder: Binder) -> Result<Self, IvError> {
        // Required bindings remain default-qualified, even if named ones exist.
        binder.bindings.get(Key::<dyn AcceptanceProfile>::DEFAULT)?;
        binder.bindings.get(Key::<dyn ModelLoaderSet>::DEFAULT)?;
        binder
            .bindings
            .default_with::<dyn MemoryBudget>(|| Arc::new(UnlimitedMemoryBudget));
        binder
            .bindings
            .default_with::<dyn InferenceStateBudget>(|| Arc::new(UnlimitedInferenceStateBudget));
        binder
            .bindings
            .default_with::<dyn AcceleratorProbe>(|| FakeAcceleratorProbe::empty());
        binder
            .bindings
            .default_with::<dyn TextEmbedder>(|| Arc::new(StubTextEmbedder::with_defaults()));
        Ok(Self {
            bindings: Arc::new(binder.bindings),
        })
    }

    /// Resolve an exact service type and qualifier, sharing its registered instance.
    ///
    /// Missing keys return an error; named lookup never falls back to a default.
    /// Resolution creates no providers. Cloned injectors share the same registry.
    /// The returned `Arc` is independently owned and may outlive this handle.
    /// Shared provider state may change through interior mutability even though
    /// the registry no longer permits registration or replacement.
    ///
    /// # Errors
    ///
    /// Returns [`IvError::UnboundKey`] for a missing exact key. The six built-in
    /// default services retain [`IvError::Unbound`] compatibility semantics;
    /// required defaults are validated and optional defaults filled at build time.
    ///
    /// # Example: exact lookup and independently owned results
    ///
    /// ```
    /// use std::sync::Arc;
    /// use uie_iv::{Binder, Injector, IvError, Key, Module, Named, uie::OverrideCiModule};
    /// let key = Key::<String>::named(Named::Ci);
    /// let retained = {
    ///     let mut binder = Binder::default();
    ///     OverrideCiModule.install(&mut binder);
    ///     binder.bind(key, Arc::new(String::from("shared service")))?;
    ///     let injector = Injector::from_binder(binder)?;
    ///     assert!(Arc::ptr_eq(&injector.get(key)?, &injector.clone().get(key)?));
    ///     assert!(matches!(injector.get(Key::<String>::named(Named::Live)),
    ///         Err(IvError::UnboundKey { name: Named::Live, .. })));
    ///     // String registration does not also register the distinct str type.
    ///     assert!(matches!(injector.get(Key::<str>::named(Named::Ci)),
    ///         Err(IvError::UnboundKey { name: Named::Ci, .. })));
    ///     injector.get(key)?
    /// };
    /// assert_eq!(retained.as_str(), "shared service"); // Injector has been dropped.
    /// # Ok::<(), IvError>(())
    /// ```
    pub fn get<T: ?Sized + Send + Sync + 'static>(&self, key: Key<T>) -> Result<Arc<T>, IvError> {
        self.bindings.get(key).map(Arc::clone)
    }

    fn default_provider<T: ?Sized + Send + Sync + 'static>(&self) -> &Arc<T> {
        self.bindings
            .get(Key::DEFAULT)
            .expect("default service validated at injector construction")
    }

    /// Borrow the resolved profile controlling CI/live acceptance behavior.
    pub fn acceptance_profile(&self) -> &dyn AcceptanceProfile {
        self.default_provider::<dyn AcceptanceProfile>().as_ref()
    }

    /// Create a fresh ordered loader chain from the shared provider.
    ///
    /// Stamps each loader with the shared inference-state budget. This does not
    /// automatically reserve weight residency or make every loader honor a budget.
    /// The host owns the returned vector; loader selection still uses first match.
    /// Built-in providers create fresh loader objects. A custom provider can
    /// share implementation state, so a fresh vector does not guarantee isolation.
    ///
    /// ```
    /// use uie_iv::{Injector, uie::OverrideCiModule};
    /// let injector = Injector::from_modules(&[&OverrideCiModule])?;
    /// let mut first = injector.loaders();
    /// let second = injector.loaders();
    /// first.clear();
    /// assert_eq!(second.len(), 1); // Collections are independently owned.
    /// assert_eq!(second[0].format_id(), "stub");
    /// # Ok::<(), uie_iv::IvError>(())
    /// ```
    pub fn loaders(&self) -> Vec<Box<dyn ModelLoader>> {
        let mut loaders = self.default_provider::<dyn ModelLoaderSet>().loaders();
        let budget = self.inference_state_budget();
        for loader in &mut loaders {
            loader.bind_inference_state_budget(Arc::clone(&budget));
        }
        loaders
    }

    /// Injected memory budget (US-025); defaults to unlimited when unbound.
    pub fn memory_budget(&self) -> Arc<dyn MemoryBudget> {
        Arc::clone(self.default_provider())
    }

    /// Injected KV / context budget (US-027); defaults to unlimited when unbound.
    pub fn inference_state_budget(&self) -> Arc<dyn InferenceStateBudget> {
        Arc::clone(self.default_provider())
    }

    /// Injected accelerator probe (US-030 / US-031); defaults to empty (CPU-only).
    pub fn accelerator_probe(&self) -> Arc<dyn AcceleratorProbe> {
        Arc::clone(self.default_provider())
    }

    /// Injected text embedder (US-033); defaults to [`StubTextEmbedder`].
    pub fn text_embedder(&self) -> Arc<dyn TextEmbedder> {
        Arc::clone(self.default_provider())
    }
}
