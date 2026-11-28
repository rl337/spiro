// US-039: compose custom named services with an isolated override.
// No model files, environment configuration, or network services are needed.
use std::sync::Arc;

use uie_iv::{uie::OverrideCiModule, Binder, Injector, IvError, Key, Module, Named};

trait TextFormatter: Send + Sync {
    fn format(&self, text: &str) -> String;
}

struct PrefixFormatter {
    prefix: &'static str,
}

impl TextFormatter for PrefixFormatter {
    fn format(&self, text: &str) -> String {
        format!("{}{text}", self.prefix)
    }
}

const DEFAULT: Key<dyn TextFormatter> = Key::DEFAULT;
const CI: Key<dyn TextFormatter> = Key::named(Named::Ci);
const LIVE: Key<dyn TextFormatter> = Key::named(Named::Live);

struct Formatters;

impl Module for Formatters {
    fn install(&self, binder: &mut Binder) {
        // This baseline treats duplicate installation as a programmer error.
        // Use fallible Binder calls in bootstrap when conflicts should propagate.
        for (key, prefix) in [(DEFAULT, "default:"), (CI, "ci:"), (LIVE, "initial:")] {
            binder
                .bind(key, Arc::new(PrefixFormatter { prefix }))
                .expect("formatter baseline must be installed only once");
        }
    }
}

struct ReplaceLive;

impl Module for ReplaceLive {
    fn install(&self, binder: &mut Binder) {
        // Replace only this exact service type/name; leave DEFAULT and CI alone.
        binder.override_binding(LIVE, Arc::new(PrefixFormatter { prefix: "live:" }));
    }
}

fn main() -> Result<(), IvError> {
    // UIE still requires its default profile/loader bindings, even for custom services.
    let injector = Injector::from_modules(&[&OverrideCiModule, &Formatters, &ReplaceLive])?;
    assert_eq!(injector.get(DEFAULT)?.format("hello"), "default:hello");
    assert_eq!(injector.get(CI)?.format("hello"), "ci:hello");
    assert_eq!(injector.get(LIVE)?.format("hello"), "live:hello");

    // Qualifiers do not change the default acceptance profile.
    assert_eq!(injector.acceptance_profile().id(), "ci");
    let cloned = injector.clone();
    assert!(Arc::ptr_eq(&injector.get(LIVE)?, &cloned.get(LIVE)?));

    // No name fallback, and no implicit concrete/trait registration.
    assert!(matches!(
        injector.get(Key::<dyn TextFormatter>::named(Named::Serve)),
        Err(IvError::UnboundKey {
            name: Named::Serve,
            ..
        })
    ));
    assert!(matches!(
        injector.get(Key::<PrefixFormatter>::named(Named::Ci)),
        Err(IvError::UnboundKey {
            name: Named::Ci,
            ..
        })
    ));
    Ok(())
}
