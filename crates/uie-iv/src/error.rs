//! Structured composition errors, independent of inference failures.

use thiserror::Error;

use crate::Named;

/// Composition failures returned by the binder and injector.
///
/// Match variants rather than display strings. Provider load failures are separate
/// core errors, not additional variants of this enum.
#[derive(Debug, Error)]
pub enum IvError {
    /// A required named slot is absent when resolving an injector.
    ///
    /// Currently the required slots are `acceptance_profile` and `loader_set`; the
    /// missing slot name is carried as diagnostic data.
    #[error("dependency not bound: {0}")]
    Unbound(&'static str),
    /// A `bind_*` call attempted to replace an existing slot.
    ///
    /// The original binding is retained. Use an explicit `override_*` call when
    /// replacement is intentional; module installation does not propagate this error.
    #[error("duplicate binding: {0}")]
    Duplicate(&'static str),
    /// Resolution found no provider for this exact service type and qualifier.
    #[error("dependency not bound: {service} ({name:?})")]
    UnboundKey {
        /// Exact Rust service type requested.
        service: &'static str,
        /// Qualifier requested; resolution never falls back to another name.
        name: Named,
    },
    /// Registration attempted to replace an occupied typed key.
    #[error("duplicate binding: {service} ({name:?})")]
    DuplicateKey {
        /// Exact Rust service type registered.
        service: &'static str,
        /// Qualifier of the retained binding.
        name: Named,
    },
}
