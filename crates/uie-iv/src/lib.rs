#![doc = concat!(
    include_str!("../README.md"),
    "\n# Worked example: Compose services and execute a model\n\n```rust\n",
    include_str!("../examples/compose.rs"),
    "\n```\n",
    "\n# Worked example: custom named services\n\n",
    "This example registers trait-object services in a module, replaces one name,\n",
    "and checks exact lookup and shared ownership without model files or services.\n\n```rust\n",
    include_str!("../examples/named_bindings.rs"),
    "\n```\n",
)]
#![deny(missing_docs)]
#![doc(test(attr(deny(warnings))))]

pub mod binder;
pub mod error;
pub mod injector;
pub mod key;
pub mod module;
mod registry;
pub mod uie;

pub use binder::Binder;
pub use error::IvError;
pub use injector::Injector;
pub use key::{Key, Named};
pub use module::{install_modules, Module};

/// Build an acceptance graph from environment-owned configuration.
///
/// This reads the acceptance profile through its module. Use explicit modules
/// for deterministic tests. Missing required bindings return [`IvError`].
pub fn acceptance_injector() -> Result<Injector, IvError> {
    Injector::from_modules(&[&uie::modules::AcceptanceEnvModule])
}

/// Build the server graph using `UIE_SERVE_PROFILE` through its owning module.
///
/// This does not start a server or load weights. Missing required bindings
/// return [`IvError`]; default budgets are unlimited and embeddings are a stub.
pub fn serve_injector() -> Result<Injector, IvError> {
    Injector::from_modules(&[&uie::modules::ServeEnvModule])
}

pub use uie::profile::serve_loader_mode_from_env;
