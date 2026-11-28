//! UIE-specific provider contracts, bootstrap policies, and built-in modules.
//!
//! Applications compose these through [`crate::Injector`]; optional Cargo
//! features enable live implementations, not a different DI container.

pub mod loaders;
pub mod modules;
pub mod profile;

pub use loaders::{LiveLoaderSet, ModelLoaderSet, StubOnlyLoaderSet};
pub use modules::{
    AcceptanceEnvModule, OverrideCiModule, OverrideFakeAcceleratorProbeModule,
    OverrideFakeInferenceStateBudgetModule, OverrideFakeMemoryBudgetModule, OverrideLiveModule,
    ServeEnvModule,
};
pub use profile::{
    acceptance_mode_from_env, serve_loader_mode_from_env, AcceptanceMode, AcceptanceProfile,
    CiAcceptanceProfile, LiveAcceptanceProfile, ServeLoaderMode,
};
