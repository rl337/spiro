//! CI vs live **acceptance profile** (replaces `if live` gates).

use std::sync::Arc;

/// Acceptance-test policy resolved by an injector.
///
/// Each injector has one profile; distinct injectors can have different profiles
/// in the same process. Profile policy does not probe real-model readiness.
pub trait AcceptanceProfile: Send + Sync {
    /// Diagnostic profile identity (`ci` or `live` for built-in profiles).
    fn id(&self) -> &'static str;

    /// When false, live integration tests record `live_skipped_ci` and return.
    fn run_live_integration(&self) -> bool;

    /// Return whether a named live test should skip and emit a tracing event.
    ///
    /// This does not alter test-runner state: the caller must return/skip its test
    /// when true, and capture its required story events separately.
    ///
    /// ```
    /// use uie_iv::uie::{AcceptanceProfile, CiAcceptanceProfile, LiveAcceptanceProfile};
    /// assert!(CiAcceptanceProfile.skip_live_test("live_model_example"));
    /// assert!(!LiveAcceptanceProfile.skip_live_test("live_model_example"));
    /// ```
    fn skip_live_test(&self, test_name: &str) -> bool {
        if self.run_live_integration() {
            return false;
        }
        tracing::info!(
            target: "uie_iv",
            test = test_name,
            profile = self.id(),
            "skip live test (CI profile)"
        );
        true
    }
}

/// Deterministic profile: live integrations are disabled.
#[derive(Debug, Default, Clone, Copy)]
pub struct CiAcceptanceProfile;

impl AcceptanceProfile for CiAcceptanceProfile {
    fn id(&self) -> &'static str {
        "ci"
    }

    fn run_live_integration(&self) -> bool {
        false
    }
}

/// Live-test policy: integrations are enabled, not guaranteed ready.
///
/// This performs no server probe, loader-feature check, or model download.
#[derive(Debug, Default, Clone, Copy)]
pub struct LiveAcceptanceProfile;

impl AcceptanceProfile for LiveAcceptanceProfile {
    fn id(&self) -> &'static str {
        "live"
    }

    fn run_live_integration(&self) -> bool {
        true
    }
}

/// Acceptance mode consumed when constructing a profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcceptanceMode {
    /// Deterministic CI/stub acceptance mode.
    Ci,
    /// Live integration mode; available loaders still depend on Cargo features.
    Live,
}

/// Read `UIE_ACCEPTANCE_MODE` each time this helper is called.
///
/// Case-insensitive `live`, `real`, or `local` selects live; other values,
/// including missing or non-Unicode values, select CI. Environment modules call
/// this during graph construction; it is not a cached global profile.
pub fn acceptance_mode_from_env() -> AcceptanceMode {
    match std::env::var("UIE_ACCEPTANCE_MODE")
        .unwrap_or_else(|_| "ci".into())
        .to_ascii_lowercase()
        .as_str()
    {
        "live" | "real" | "local" => AcceptanceMode::Live,
        _ => AcceptanceMode::Ci,
    }
}

/// Create an owned shared built-in profile without consulting the environment.
///
/// Use this in custom modules for explicit, deterministic composition.
pub fn profile_for_mode(mode: AcceptanceMode) -> Arc<dyn AcceptanceProfile> {
    match mode {
        AcceptanceMode::Ci => Arc::new(CiAcceptanceProfile),
        AcceptanceMode::Live => Arc::new(LiveAcceptanceProfile),
    }
}

/// Serve / daemon profile from `UIE_SERVE_PROFILE` (`stub` default, `live` adds optional loaders).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServeLoaderMode {
    /// Install only the deterministic stub model loader.
    StubOnly,
    /// Live integration mode; available loaders still depend on Cargo features.
    Live,
}

/// Read `UIE_SERVE_PROFILE` on this call.
///
/// Case-insensitive `live` or `all` selects live loaders; missing/unrecognized
/// values select stub-only. This helper does not verify compiled live features.
/// Host bootstrap modules own this environment access; inference call sites do not.
pub fn serve_loader_mode_from_env() -> ServeLoaderMode {
    match std::env::var("UIE_SERVE_PROFILE")
        .unwrap_or_else(|_| "stub".into())
        .to_ascii_lowercase()
        .as_str()
    {
        "live" | "all" => ServeLoaderMode::Live,
        _ => ServeLoaderMode::StubOnly,
    }
}
