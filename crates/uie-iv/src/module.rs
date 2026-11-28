//! ``Module`` installs bindings (pyiv ``Config.configure``).

use crate::binder::Binder;

/// Contributes bindings into a shared injector graph.
///
/// The host owns modules and installs them synchronously in slice order. The
/// injector does not retain module references: installed providers must own
/// their configuration/resources. Install only the slots your module owns.
///
/// # Example: a baseline with explicit conflict handling
///
/// Here a duplicate baseline is a programmer configuration error, so `expect`
/// deliberately panics. To return conflicts instead, use the fallible binder
/// from host bootstrap and finish with [`crate::Injector::from_binder`].
///
/// ```
/// use std::sync::Arc;
/// use uie_iv::{Binder, Injector, Module};
/// use uie_iv::uie::{CiAcceptanceProfile, StubOnlyLoaderSet};
///
/// struct Baseline;
/// impl Module for Baseline {
///     fn install(&self, binder: &mut Binder) {
///         binder.bind_acceptance_profile(Arc::new(CiAcceptanceProfile))
///             .expect("Baseline profile must be installed only once");
///         binder.bind_loader_set(Arc::new(StubOnlyLoaderSet))
///             .expect("Baseline loader set must be installed only once");
///     }
/// }
/// let injector = Injector::from_modules(&[&Baseline])?;
/// assert_eq!(injector.acceptance_profile().id(), "ci");
/// assert_eq!(injector.loaders().len(), 1);
/// # Ok::<(), uie_iv::IvError>(())
/// ```
pub trait Module: Send + Sync {
    /// Install bindings synchronously into the shared binder.
    ///
    /// This signature cannot return errors. Custom modules must deliberately handle
    /// bind errors; built-in environment modules currently discard duplicates.
    /// Keep configuration on the owning provider; use overrides for deterministic tests.
    fn install(&self, binder: &mut Binder);
}

/// Install several modules in order (later overrides allowed via binder policy).
///
/// Modules are borrowed only during installation; the binder owns the installed
/// providers. This function returns no binding errors and performs no rollback.
/// A module panic propagates, potentially leaving a partially configured binder.
pub fn install_modules(modules: &[&dyn Module], binder: &mut Binder) {
    for m in modules {
        m.install(binder);
    }
}
