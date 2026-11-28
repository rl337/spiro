//! Registration surface (pyiv ``Binder`` / ``Config.register``).

use std::sync::Arc;

use uie_core::accelerator::AcceleratorProbe;
use uie_core::resource::{InferenceStateBudget, MemoryBudget};
use uie_embeddings::TextEmbedder;

use crate::error::IvError;
use crate::key::Key;
use crate::registry::Registry;
use crate::uie::loaders::ModelLoaderSet;
use crate::uie::profile::AcceptanceProfile;

/// Mutable dependency registry used only while composing an injector.
///
/// `bind_*` rejects duplicates without replacing existing values; `override_*`
/// replaces intentionally. Install order therefore matters. This type does not
/// read environment variables or load weights.
#[derive(Default)]
pub struct Binder {
    pub(crate) bindings: Registry,
}

impl Binder {
    /// Register a shared provider under an exact service type and qualifier.
    ///
    /// Duplicate registration retains the original provider. Declare a trait-object
    /// key explicitly to register a concrete implementation as that trait.
    /// Providers are constructed eagerly by the caller: registration does not
    /// invoke a factory, inject fields, or infer trait conversions.
    ///
    /// # Errors
    ///
    /// Returns [`IvError::DuplicateKey`] for an occupied key, except that the six
    /// legacy UIE default services retain [`IvError::Duplicate`] for compatibility.
    ///
    /// # Example: duplicate registration preserves the first instance
    ///
    /// ```
    /// use std::sync::Arc;
    /// use uie_iv::{Binder, Injector, IvError, Key, Module, Named, uie::OverrideCiModule};
    /// let mut binder = Binder::default();
    /// OverrideCiModule.install(&mut binder);
    /// let key = Key::<String>::named(Named::Ci);
    /// let first = Arc::new(String::from("first provider"));
    /// binder.bind(key, Arc::clone(&first))?;
    /// assert!(matches!(binder.bind(key, Arc::new(String::from("duplicate"))),
    ///     Err(IvError::DuplicateKey { name: Named::Ci, .. })));
    /// let injector = Injector::from_binder(binder)?;
    /// assert!(Arc::ptr_eq(&injector.get(key)?, &first));
    /// # Ok::<(), IvError>(())
    /// ```
    pub fn bind<T: ?Sized + Send + Sync + 'static>(
        &mut self,
        key: Key<T>,
        provider: Arc<T>,
    ) -> Result<(), IvError> {
        self.bindings.bind(key, provider)
    }

    /// Replace only this key, or create it if absent. Other names are unchanged.
    ///
    /// This mutates the pre-build registry without validation. Already-constructed
    /// injectors are not modified; they own their completed binding registry.
    ///
    /// # Example: insert or replace one name without changing another
    ///
    /// ```
    /// use std::sync::Arc;
    /// use uie_iv::{Binder, Injector, Key, Module, Named, uie::OverrideCiModule};
    /// let mut binder = Binder::default();
    /// OverrideCiModule.install(&mut binder);
    /// let ci = Key::<String>::named(Named::Ci);
    /// let live = Key::<String>::named(Named::Live);
    /// let retained = Arc::new(String::from("ci"));
    /// binder.bind(ci, Arc::clone(&retained))?;
    /// binder.override_binding(live, Arc::new(String::from("initial"))); // Inserts.
    /// binder.override_binding(live, Arc::new(String::from("replacement")));
    /// let injector = Injector::from_binder(binder)?;
    /// assert_eq!(injector.get(live)?.as_str(), "replacement");
    /// assert!(Arc::ptr_eq(&injector.get(ci)?, &retained));
    /// # Ok::<(), uie_iv::IvError>(())
    /// ```
    pub fn override_binding<T: ?Sized + Send + Sync + 'static>(
        &mut self,
        key: Key<T>,
        provider: Arc<T>,
    ) {
        self.bindings.replace(key, provider);
    }

    /// Bind the acceptance profile.
    ///
    /// Returns [`IvError::Duplicate`] if already bound; preserves the prior binding.
    pub fn bind_acceptance_profile(
        &mut self,
        profile: Arc<dyn AcceptanceProfile>,
    ) -> Result<(), IvError> {
        self.bind(Key::DEFAULT, profile)
    }

    /// Bind the ordered loader provider.
    ///
    /// Returns [`IvError::Duplicate`] if already bound; preserves the prior binding.
    pub fn bind_loader_set(&mut self, set: Arc<dyn ModelLoaderSet>) -> Result<(), IvError> {
        self.bind(Key::DEFAULT, set)
    }

    /// Bind the weight residency budget.
    ///
    /// Returns [`IvError::Duplicate`] if already bound; preserves the prior binding.
    pub fn bind_memory_budget(&mut self, budget: Arc<dyn MemoryBudget>) -> Result<(), IvError> {
        self.bind(Key::DEFAULT, budget)
    }

    /// Bind the completion-state budget.
    ///
    /// Returns [`IvError::Duplicate`] if already bound; preserves the prior binding.
    pub fn bind_inference_state_budget(
        &mut self,
        budget: Arc<dyn InferenceStateBudget>,
    ) -> Result<(), IvError> {
        self.bind(Key::DEFAULT, budget)
    }

    /// Replace the acceptance profile, including an existing binding, without validation.
    pub fn override_acceptance_profile(&mut self, profile: Arc<dyn AcceptanceProfile>) {
        self.override_binding(Key::DEFAULT, profile);
    }

    /// Replace the ordered loader provider, including an existing binding, without validation.
    pub fn override_loader_set(&mut self, set: Arc<dyn ModelLoaderSet>) {
        self.override_binding(Key::DEFAULT, set);
    }

    /// Replace the weight residency budget, including an existing binding, without validation.
    pub fn override_memory_budget(&mut self, budget: Arc<dyn MemoryBudget>) {
        self.override_binding(Key::DEFAULT, budget);
    }

    /// Replace the completion-state budget, including an existing binding, without validation.
    pub fn override_inference_state_budget(&mut self, budget: Arc<dyn InferenceStateBudget>) {
        self.override_binding(Key::DEFAULT, budget);
    }

    /// Bind the accelerator availability provider.
    ///
    /// Returns [`IvError::Duplicate`] if already bound; preserves the prior binding.
    pub fn bind_accelerator_probe(
        &mut self,
        probe: Arc<dyn AcceleratorProbe>,
    ) -> Result<(), IvError> {
        self.bind(Key::DEFAULT, probe)
    }

    /// Replace the accelerator availability provider, including an existing binding, without validation.
    pub fn override_accelerator_probe(&mut self, probe: Arc<dyn AcceleratorProbe>) {
        self.override_binding(Key::DEFAULT, probe);
    }

    /// Bind the string-to-vector provider.
    ///
    /// Returns [`IvError::Duplicate`] if already bound; preserves the prior binding.
    pub fn bind_text_embedder(&mut self, embedder: Arc<dyn TextEmbedder>) -> Result<(), IvError> {
        self.bind(Key::DEFAULT, embedder)
    }

    /// Replace the string-to-vector provider, including an existing binding, without validation.
    pub fn override_text_embedder(&mut self, embedder: Arc<dyn TextEmbedder>) {
        self.override_binding(Key::DEFAULT, embedder);
    }
}
