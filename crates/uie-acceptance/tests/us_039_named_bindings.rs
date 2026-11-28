//! US-039: exact typed names, defaults, overrides, and shared providers.
use std::any::type_name;
use std::sync::Arc;

use uie_acceptance::{assert_story_events, StoryEventLog};
use uie_core::accelerator::AcceleratorProbe;
use uie_core::resource::{FakeMemoryBudget, InferenceStateBudget, MemoryBudget};
use uie_embeddings::TextEmbedder;
use uie_iv::uie::{
    AcceptanceProfile, CiAcceptanceProfile, LiveAcceptanceProfile, ModelLoaderSet,
    OverrideCiModule, StubOnlyLoaderSet,
};
use uie_iv::{Binder, Injector, IvError, Key, Module, Named};

const CI: Key<dyn AcceptanceProfile> = Key::named(Named::Ci);
const LIVE: Key<dyn AcceptanceProfile> = Key::named(Named::Live);

struct NamedProfiles;
impl Module for NamedProfiles {
    fn install(&self, binder: &mut Binder) {
        binder.bind(CI, Arc::new(CiAcceptanceProfile)).unwrap();
        binder.bind(LIVE, Arc::new(LiveAcceptanceProfile)).unwrap();
        // A different trait under the same name is an independent entry.
        binder
            .bind(
                Key::<dyn ModelLoaderSet>::named(Named::Ci),
                Arc::new(StubOnlyLoaderSet),
            )
            .unwrap();
    }
}

struct ReplaceLive {
    provider: Arc<dyn AcceptanceProfile>,
}
impl Module for ReplaceLive {
    fn install(&self, binder: &mut Binder) {
        binder.override_binding(LIVE, Arc::clone(&self.provider));
    }
}

#[test]
fn us_039_modules_resolve_named_traits_and_share_instances() {
    let mut log = StoryEventLog::new("US-039");
    let injector = Injector::from_modules(&[&OverrideCiModule, &NamedProfiles]).unwrap();
    assert_eq!(injector.get(CI).unwrap().id(), "ci");
    assert_eq!(injector.get(LIVE).unwrap().id(), "live");
    assert_eq!(injector.acceptance_profile().id(), "ci");
    assert_eq!(
        injector
            .get(Key::<dyn ModelLoaderSet>::named(Named::Ci))
            .unwrap()
            .loaders()[0]
            .format_id(),
        "stub"
    );
    assert!(Arc::ptr_eq(
        &injector.get(LIVE).unwrap(),
        &injector.clone().get(LIVE).unwrap()
    ));
    // Generic defaults and typed accessors return the very same provider.
    let default = injector.get(Key::<dyn AcceptanceProfile>::DEFAULT).unwrap();
    assert!(std::ptr::eq(
        default.as_ref(),
        injector.acceptance_profile()
    ));
    log.record("named_providers_resolved");
    log.record("provider_instances_shared");
    assert_story_events(
        &log,
        &["named_providers_resolved", "provider_instances_shared"],
    );
}

#[test]
fn us_039_duplicate_preserves_provider_and_override_changes_only_one_key() {
    let mut log = StoryEventLog::new("US-039");
    let mut binder = Binder::default();
    OverrideCiModule.install(&mut binder);
    let first: Arc<dyn AcceptanceProfile> = Arc::new(LiveAcceptanceProfile);
    binder.bind(LIVE, Arc::clone(&first)).unwrap();
    let err = binder
        .bind(LIVE, Arc::new(CiAcceptanceProfile))
        .unwrap_err();
    assert!(
        matches!(err, IvError::DuplicateKey { service, name: Named::Live }
        if service == type_name::<dyn AcceptanceProfile>())
    );
    let injector = Injector::from_binder(binder).unwrap();
    assert!(Arc::ptr_eq(&first, &injector.get(LIVE).unwrap()));

    let default: Arc<dyn AcceptanceProfile> = Arc::new(CiAcceptanceProfile);
    let ci: Arc<dyn AcceptanceProfile> = Arc::new(CiAcceptanceProfile);
    let replacement: Arc<dyn AcceptanceProfile> = Arc::new(CiAcceptanceProfile);
    let mut binder = Binder::default();
    OverrideCiModule.install(&mut binder);
    binder.override_acceptance_profile(Arc::clone(&default));
    binder.bind(CI, Arc::clone(&ci)).unwrap();
    binder.bind(LIVE, Arc::clone(&first)).unwrap();
    ReplaceLive {
        provider: Arc::clone(&replacement),
    }
    .install(&mut binder);
    let replaced = Injector::from_binder(binder).unwrap();
    assert!(Arc::ptr_eq(&replaced.get(LIVE).unwrap(), &replacement));
    assert!(Arc::ptr_eq(&replaced.get(CI).unwrap(), &ci));
    assert!(Arc::ptr_eq(
        &replaced.get(Key::<dyn AcceptanceProfile>::DEFAULT).unwrap(),
        &default
    ));
    // The old injector keeps the original instance after another graph is built.
    assert_eq!(injector.get(LIVE).unwrap().id(), "live");
    log.record("duplicate_retained_provider");
    log.record("named_override_isolated");
    assert_story_events(
        &log,
        &["duplicate_retained_provider", "named_override_isolated"],
    );
}

#[test]
fn us_039_missing_keys_never_fall_back_or_satisfy_required_defaults() {
    let mut log = StoryEventLog::new("US-039");
    let injector = Injector::from_modules(&[&OverrideCiModule, &NamedProfiles]).unwrap();
    let err = injector
        .get(Key::<dyn AcceptanceProfile>::named(Named::Serve))
        .err()
        .unwrap();
    assert!(
        matches!(err, IvError::UnboundKey { service, name: Named::Serve }
        if service == type_name::<dyn AcceptanceProfile>())
    );
    assert!(err.to_string().contains("Serve"));

    let mut binder = Binder::default();
    NamedProfiles.install(&mut binder);
    assert!(matches!(
        Injector::from_binder(binder),
        Err(IvError::Unbound("acceptance_profile"))
    ));
    let mut binder = Binder::default();
    NamedProfiles.install(&mut binder);
    binder
        .bind(
            Key::<dyn AcceptanceProfile>::DEFAULT,
            Arc::new(CiAcceptanceProfile),
        )
        .unwrap();
    assert!(matches!(
        Injector::from_binder(binder),
        Err(IvError::Unbound("loader_set"))
    ));

    // Concrete registration does not implicitly bind the trait it implements.
    let mut binder = Binder::default();
    OverrideCiModule.install(&mut binder);
    binder
        .bind(
            Key::<CiAcceptanceProfile>::named(Named::Serve),
            Arc::new(CiAcceptanceProfile),
        )
        .unwrap();
    let injector = Injector::from_binder(binder).unwrap();
    assert!(injector
        .get(Key::<CiAcceptanceProfile>::named(Named::Serve))
        .is_ok());
    assert!(matches!(
        injector.get(Key::<dyn AcceptanceProfile>::named(Named::Serve)),
        Err(IvError::UnboundKey { .. })
    ));
    log.record("missing_binding_reported");
    log.record("required_defaults_enforced");
    assert_story_events(
        &log,
        &["missing_binding_reported", "required_defaults_enforced"],
    );
}

#[test]
fn us_039_generic_and_typed_default_bindings_interoperate() {
    let mut log = StoryEventLog::new("US-039");
    let mut binder = Binder::default();
    binder
        .bind(
            Key::<dyn AcceptanceProfile>::DEFAULT,
            Arc::new(CiAcceptanceProfile),
        )
        .unwrap();
    assert!(matches!(
        binder.bind_acceptance_profile(Arc::new(LiveAcceptanceProfile)),
        Err(IvError::Duplicate("acceptance_profile"))
    ));
    binder.bind_loader_set(Arc::new(StubOnlyLoaderSet)).unwrap();
    assert!(matches!(
        binder.bind(
            Key::<dyn ModelLoaderSet>::DEFAULT,
            Arc::new(StubOnlyLoaderSet)
        ),
        Err(IvError::Duplicate("loader_set"))
    ));
    let named: Arc<dyn MemoryBudget> = FakeMemoryBudget::with_capacity(42);
    binder
        .bind(
            Key::<dyn MemoryBudget>::named(Named::Serve),
            Arc::clone(&named),
        )
        .unwrap();
    let default: Arc<dyn MemoryBudget> = FakeMemoryBudget::with_capacity(100);
    binder.override_binding(Key::<dyn MemoryBudget>::DEFAULT, Arc::clone(&default));
    let injector = Injector::from_binder(binder).unwrap();
    assert!(Arc::ptr_eq(&default, &injector.memory_budget()));
    assert!(Arc::ptr_eq(
        &default,
        &injector.get(Key::<dyn MemoryBudget>::DEFAULT).unwrap()
    ));
    assert!(Arc::ptr_eq(
        &named,
        &injector
            .get(Key::<dyn MemoryBudget>::named(Named::Serve))
            .unwrap()
    ));
    assert!(Arc::ptr_eq(
        &injector.inference_state_budget(),
        &injector
            .get(Key::<dyn InferenceStateBudget>::DEFAULT)
            .unwrap()
    ));
    assert!(Arc::ptr_eq(
        &injector.accelerator_probe(),
        &injector.get(Key::<dyn AcceleratorProbe>::DEFAULT).unwrap()
    ));
    assert!(Arc::ptr_eq(
        &injector.text_embedder(),
        &injector.get(Key::<dyn TextEmbedder>::DEFAULT).unwrap()
    ));
    log.record("default_methods_interoperate");
    assert_story_events(&log, &["default_methods_interoperate"]);
}

#[test]
fn us_039_named_optional_service_does_not_suppress_default() {
    let mut log = StoryEventLog::new("US-039");
    let mut binder = Binder::default();
    binder
        .bind_acceptance_profile(Arc::new(CiAcceptanceProfile))
        .unwrap();
    binder.bind_loader_set(Arc::new(StubOnlyLoaderSet)).unwrap();
    binder
        .bind(
            Key::<dyn MemoryBudget>::named(Named::Live),
            FakeMemoryBudget::with_capacity(7),
        )
        .unwrap();
    // Custom host services can use the same registry without adding typed slots.
    binder.override_binding(
        Key::<String>::named(Named::Live),
        Arc::new("custom".to_owned()),
    );
    let injector = Injector::from_binder(binder).unwrap();
    assert_eq!(injector.memory_budget().capacity_bytes(), None);
    assert_eq!(
        injector
            .get(Key::<dyn MemoryBudget>::named(Named::Live))
            .unwrap()
            .capacity_bytes(),
        Some(7)
    );
    assert_eq!(
        injector
            .get(Key::<String>::named(Named::Live))
            .unwrap()
            .as_str(),
        "custom"
    );
    assert!(Arc::ptr_eq(
        &injector.text_embedder(),
        &injector.clone().text_embedder()
    ));
    log.record("optional_defaults_retained");
    assert_story_events(&log, &["optional_defaults_retained"]);
}
