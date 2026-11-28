//! Memory admission / residency budgets (US-025).
//!
//! Domain types only — composition roots bind concrete providers via `uie-iv`.

#![deny(missing_docs)]

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::error::{Error, Result};

/// How trustworthy a byte estimate is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EstimateConfidence {
    /// Exact known size (tests / synthetic).
    Exact,
    /// From filesystem length (weights ≈ file; workspace unknown).
    FileSize,
    /// Best-effort placeholder; consumers may treat conservatively.
    Unknown,
}

/// Estimated model-weight residency, with provenance and confidence.
///
/// A file length is not a measurement of total RAM, KV cache, or scratch space.
/// The provider decides how estimates affect admission; no allocation occurs here.
#[derive(Debug, Clone)]
pub struct MemoryEstimate {
    /// Estimated weight-residency bytes, not observed physical-memory usage.
    pub bytes: u64,
    /// Provenance/confidence of the estimate; does not validate its accuracy.
    pub confidence: EstimateConfidence,
    /// Caller-supplied diagnostic label for the estimate.
    pub source: String,
}

impl MemoryEstimate {
    /// Label a byte estimate exact. The caller, not this constructor, substantiates it.
    pub fn exact(bytes: u64, source: impl Into<String>) -> Self {
        Self {
            bytes,
            confidence: EstimateConfidence::Exact,
            source: source.into(),
        }
    }

    /// Label bytes as a filesystem-length estimate; does not read the file.
    pub fn from_file_len(bytes: u64, path_label: impl Into<String>) -> Self {
        Self {
            bytes,
            confidence: EstimateConfidence::FileSize,
            source: path_label.into(),
        }
    }
}

/// Held while a load is in flight; must [`MemoryBudget::release`] or [`MemoryBudget::commit`].
#[derive(Debug)]
pub struct Reservation {
    /// Provider-issued token; pass unchanged to that provider's release/commit.
    pub id: u64,
    /// Number of bytes held by this in-flight reservation.
    pub bytes: u64,
}

/// Decision recorded for observability / StoryEventLog mapping.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdmissionEvent {
    /// A reservation was granted before loading.
    Reserve {
        /// Reservation id for correlating events; not a new live token.
        id: u64,
        /// Number of bytes reserved for the pending load.
        bytes: u64,
        /// Caller-supplied diagnostic label for the estimate.
        source: String,
    },
    /// A request was refused without a reservation.
    Reject {
        /// Number of bytes requested by the refused estimate.
        bytes: u64,
        /// Capacity available at the rejection decision, in bytes.
        remaining: u64,
        /// Caller-supplied diagnostic label for the estimate.
        source: String,
    },
    /// An admission/reservation was released.
    Release {
        /// Id of the released reservation, for correlation.
        id: u64,
        /// Number of bytes released from pending-load accounting.
        bytes: u64,
    },
    /// A reservation became a resident-model accounting entry.
    Commit {
        /// Id of the committed reservation, for correlation.
        id: u64,
        /// Number of bytes transferred to residency accounting.
        bytes: u64,
        /// Caller-owned residency key; must distinguish simultaneously resident models.
        key: String,
    },
    /// A model residency entry was removed.
    ReleaseResidency {
        /// Caller-owned residency key; must distinguish simultaneously resident models.
        key: String,
        /// Number of bytes removed from residency accounting.
        bytes: u64,
    },
}

/// Weight-admission accounting provider for host/loader integrations.
///
/// Supplied implementations are unlimited accounting and a deterministic fake;
/// a real OS/cgroup-aware provider must be supplied separately. Calls must be
/// synchronized by the provider. Reservations are not self-releasing guards.
///
/// # Reserve, commit, and release
///
/// This deterministic provider checks accounting only, not actual RAM usage.
/// Use distinct residency keys and consume each token only once:
///
/// ```
/// use uie_core::{AdmissionEvent, Error, FakeMemoryBudget, MemoryBudget, MemoryEstimate};
/// let budget = FakeMemoryBudget::with_capacity(100);
/// let reservation = budget.try_reserve(&MemoryEstimate::exact(60, "example weights"))?;
/// assert_eq!(budget.remaining_bytes(), Some(40));
/// budget.commit(reservation, "model-a");
/// assert!(matches!(budget.try_reserve(&MemoryEstimate::exact(50, "model-b")),
///     Err(Error::AdmissionRejected { .. })));
/// budget.release_residency("model-a");
/// assert_eq!(budget.remaining_bytes(), Some(100));
/// assert!(budget.take_events().iter().any(|e| matches!(e, AdmissionEvent::Reject { .. })));
///
/// // A load that fails before commit must release its in-flight reservation.
/// let reservation = budget.try_reserve(&MemoryEstimate::exact(30, "failed load"))?;
/// budget.release(reservation);
/// assert_eq!(budget.remaining_bytes(), Some(100));
/// # Ok::<(), Error>(())
/// ```
pub trait MemoryBudget: Send + Sync {
    /// Diagnostic source of the capacity decision, not an identity or credential.
    fn budget_source(&self) -> &str;
    /// `None` = unlimited.
    fn capacity_bytes(&self) -> Option<u64>;
    /// Unreserved/uncommitted bytes at this instant; `None` means unlimited.
    /// Concurrent callers must reserve, not rely on this observational snapshot.
    fn remaining_bytes(&self) -> Option<u64>;
    /// Atomically reserve the estimate before loading; reject with a core error
    /// if unavailable. A successful reservation needs explicit release or commit;
    /// dropping [`Reservation`] does not invoke this provider automatically.
    fn try_reserve(&self, estimate: &MemoryEstimate) -> Result<Reservation>;
    /// Release an in-flight reservation after failure/cancellation.
    fn release(&self, reservation: Reservation);
    /// Transfer reservation accounting to a loaded model's caller-owned key.
    /// Implementations define key-collision policy; use unique residency keys.
    fn commit(&self, reservation: Reservation, key: &str);
    /// Release committed accounting when the owner evicts/unloads that key.
    fn release_residency(&self, key: &str);
    /// Drain provider decision events; defaults to no event capture.
    fn take_events(&self) -> Vec<AdmissionEvent> {
        Vec::new()
    }
}

/// Always admits (default for existing hosts / serve until a budget is injected).
#[derive(Debug, Default)]
pub struct UnlimitedMemoryBudget;

impl MemoryBudget for UnlimitedMemoryBudget {
    fn budget_source(&self) -> &str {
        "unlimited"
    }

    fn capacity_bytes(&self) -> Option<u64> {
        None
    }

    fn remaining_bytes(&self) -> Option<u64> {
        None
    }

    fn try_reserve(&self, estimate: &MemoryEstimate) -> Result<Reservation> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Ok(Reservation {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            bytes: estimate.bytes,
        })
    }

    fn release(&self, _reservation: Reservation) {}

    fn commit(&self, _reservation: Reservation, _key: &str) {}

    fn release_residency(&self, _key: &str) {}
}

/// Deterministic fixed-capacity budget for CI (US-025).
pub struct FakeMemoryBudget {
    capacity: u64,
    reserved: Mutex<u64>,
    committed: Mutex<HashMap<String, u64>>,
    events: Mutex<Vec<AdmissionEvent>>,
    next_id: AtomicU64,
}

impl FakeMemoryBudget {
    /// Create shared deterministic accounting with the supplied capacity in bytes.
    ///
    /// Intended for CI. It does not probe OS RAM, enforce allocator limits, or
    /// track external allocations. Use distinct keys for simultaneously resident models.
    pub fn with_capacity(capacity: u64) -> Arc<Self> {
        Arc::new(Self {
            capacity,
            reserved: Mutex::new(0),
            committed: Mutex::new(HashMap::new()),
            events: Mutex::new(Vec::new()),
            next_id: AtomicU64::new(1),
        })
    }

    fn push(&self, ev: AdmissionEvent) {
        if let Ok(mut g) = self.events.lock() {
            g.push(ev);
        }
    }

    fn used_locked(&self, reserved: u64, committed: &HashMap<String, u64>) -> u64 {
        reserved + committed.values().sum::<u64>()
    }
}

impl MemoryBudget for FakeMemoryBudget {
    fn budget_source(&self) -> &str {
        "fake"
    }

    fn capacity_bytes(&self) -> Option<u64> {
        Some(self.capacity)
    }

    fn remaining_bytes(&self) -> Option<u64> {
        let reserved = *self.reserved.lock().ok()?;
        let committed = self.committed.lock().ok()?;
        Some(
            self.capacity
                .saturating_sub(self.used_locked(reserved, &committed)),
        )
    }

    fn try_reserve(&self, estimate: &MemoryEstimate) -> Result<Reservation> {
        let mut reserved = self
            .reserved
            .lock()
            .map_err(|_| Error::Runtime("budget reserved lock poisoned".into()))?;
        let committed = self
            .committed
            .lock()
            .map_err(|_| Error::Runtime("budget committed lock poisoned".into()))?;
        let used = self.used_locked(*reserved, &committed);
        let remaining = self.capacity.saturating_sub(used);
        if estimate.bytes > remaining {
            self.push(AdmissionEvent::Reject {
                bytes: estimate.bytes,
                remaining,
                source: estimate.source.clone(),
            });
            return Err(Error::AdmissionRejected {
                estimate_bytes: estimate.bytes,
                remaining_bytes: remaining,
                budget_source: self.budget_source().into(),
                reason: format!(
                    "estimate {} exceeds remaining {} (capacity {}, source={})",
                    estimate.bytes, remaining, self.capacity, estimate.source
                ),
            });
        }
        *reserved += estimate.bytes;
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        self.push(AdmissionEvent::Reserve {
            id,
            bytes: estimate.bytes,
            source: estimate.source.clone(),
        });
        Ok(Reservation {
            id,
            bytes: estimate.bytes,
        })
    }

    fn release(&self, reservation: Reservation) {
        if let Ok(mut reserved) = self.reserved.lock() {
            *reserved = reserved.saturating_sub(reservation.bytes);
        }
        self.push(AdmissionEvent::Release {
            id: reservation.id,
            bytes: reservation.bytes,
        });
    }

    fn commit(&self, reservation: Reservation, key: &str) {
        if let Ok(mut reserved) = self.reserved.lock() {
            *reserved = reserved.saturating_sub(reservation.bytes);
        }
        if let Ok(mut committed) = self.committed.lock() {
            committed.insert(key.to_string(), reservation.bytes);
        }
        self.push(AdmissionEvent::Commit {
            id: reservation.id,
            bytes: reservation.bytes,
            key: key.to_string(),
        });
    }

    fn release_residency(&self, key: &str) {
        let bytes = self
            .committed
            .lock()
            .ok()
            .and_then(|mut c| c.remove(key))
            .unwrap_or(0);
        if bytes > 0 {
            self.push(AdmissionEvent::ReleaseResidency {
                key: key.to_string(),
                bytes,
            });
        }
    }

    fn take_events(&self) -> Vec<AdmissionEvent> {
        self.events
            .lock()
            .map(|mut g| std::mem::take(&mut *g))
            .unwrap_or_default()
    }
}

/// Context / KV state request before prefill (US-027).
#[derive(Debug, Clone)]
pub struct ContextRequest {
    /// Prompt-token count before prefill.
    pub prompt_tokens: u32,
    /// Requested maximum number of newly generated tokens.
    pub max_new_tokens: u32,
}

impl ContextRequest {
    /// Prompt plus requested generated tokens, saturating at `u32::MAX`.
    pub fn total_span(&self) -> u32 {
        self.prompt_tokens.saturating_add(self.max_new_tokens)
    }
}

/// Context admission decision; no model memory is allocated by this value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StateAdmission {
    /// Request fits the configured context budget.
    Accept {
        /// Admitted context-window size in tokens.
        n_ctx: u32,
    },
    /// Explicit shorter context offered — caller must re-request; never silent truncate.
    Negotiate {
        /// Total requested span in tokens.
        requested: u32,
        /// Offered context size in tokens.
        offered_n_ctx: u32,
    },
}

/// Recorded context decision/release event, in token units.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StateEvent {
    /// A context request fit the per-request token cap.
    Accept {
        /// Prompt-token count used for the decision.
        prompt: u32,
        /// Requested generation allowance in tokens.
        max_new: u32,
        /// Admitted/released context-window size in tokens.
        n_ctx: u32,
    },
    /// The provider offered an explicit smaller context.
    Negotiate {
        /// Total requested prompt-plus-generation span in tokens.
        requested: u32,
        /// Offered smaller context window, in tokens.
        offered: u32,
    },
    /// A request was refused without a reservation.
    Reject {
        /// Prompt-token count used for the decision.
        prompt: u32,
        /// Requested generation allowance in tokens.
        max_new: u32,
        /// Provider-reported maximum context span, in tokens.
        limit: u32,
    },
    /// An admission/reservation was released.
    Release {
        /// Admitted/released context-window size in tokens.
        n_ctx: u32,
    },
}

/// Bounds per-session KV / context (US-027). Separate from weight [`MemoryBudget`].
///
/// # Explicit context negotiation
///
/// A refusal/negotiation does not silently shorten the request. The caller
/// changes its generation allowance and asks again. This fake caps the span
/// per request, not aggregate concurrent KV bytes:
///
/// ```
/// use uie_core::{ContextRequest, Error, FakeInferenceStateBudget, InferenceStateBudget,
///     StateEvent, resolve_context_n_ctx};
/// let budget = FakeInferenceStateBudget::with_negotiate(512);
/// let too_large = ContextRequest { prompt_tokens: 100, max_new_tokens: 500 };
/// assert!(matches!(resolve_context_n_ctx(budget.as_ref(), &too_large, 512),
///     Err(Error::StateBudgetNegotiate { offered_n_ctx: 512, .. })));
/// let smaller = ContextRequest { prompt_tokens: 100, max_new_tokens: 300 };
/// let (context, admission) = resolve_context_n_ctx(budget.as_ref(), &smaller, 512)?;
/// assert_eq!(context, 512);
/// budget.release(&admission);
/// let events = budget.take_events();
/// assert!(events.iter().any(|e| matches!(e, StateEvent::Negotiate { .. })));
/// assert!(events.iter().any(|e| matches!(e, StateEvent::Release { .. })));
/// # Ok::<(), Error>(())
/// ```
pub trait InferenceStateBudget: Send + Sync {
    /// Diagnostic source for context admission decisions.
    fn budget_source(&self) -> &str;
    /// Advertised upper context span in tokens, not model weight bytes.
    fn max_context_tokens(&self) -> u32;
    /// When true, over-budget requests get [`StateAdmission::Negotiate`] instead of hard reject.
    fn allow_negotiate(&self) -> bool {
        false
    }
    /// Decide prompt + requested generation span before prefill. Return accepted
    /// context or explicit negotiation; refusal uses a core error. This interface
    /// alone does not prove a bound on concurrent physical KV allocations.
    fn admit(&self, req: &ContextRequest) -> Result<StateAdmission>;
    /// Release state admission at logical session end; no automatic RAII here.
    fn release(&self, admission: &StateAdmission);
    /// Drain context decision events; defaults to no event capture.
    fn take_events(&self) -> Vec<StateEvent> {
        Vec::new()
    }
}

/// Always admits (default until a state budget is injected).
#[derive(Debug, Default)]
pub struct UnlimitedInferenceStateBudget;

impl InferenceStateBudget for UnlimitedInferenceStateBudget {
    fn budget_source(&self) -> &str {
        "unlimited_state"
    }

    fn max_context_tokens(&self) -> u32 {
        u32::MAX
    }

    fn admit(&self, _req: &ContextRequest) -> Result<StateAdmission> {
        // Callers clamp to CompleteOptions.context_tokens via resolve_context_n_ctx.
        Ok(StateAdmission::Accept { n_ctx: u32::MAX })
    }

    fn release(&self, _admission: &StateAdmission) {}
}

/// Resolve llama `n_ctx` from a budgeted admission (US-027).
///
/// [`StateAdmission::Negotiate`] becomes [`Error::StateBudgetNegotiate`]; the
/// caller must explicitly re-request. Success returns effective context plus
/// the admission token that must later be released through the same provider.
///
/// Current calculation is `min(requested_n_ctx, admitted_n_ctx).max(256)`:
/// callers using this loader-specific helper must configure a cap of at least
/// 256. It can exceed smaller requested/admitted values and does not prove that
/// the model window or physical KV allocation is safe. Request-span admission
/// is delegated to the provider. Caps below 256 are not rejected by this helper;
/// using compatible caps is a caller constraint. This minimum is a current limitation.
///
/// # Errors
///
/// Propagates provider refusal errors or returns explicit negotiation. On a
/// negotiated outcome no success admission token is returned.
pub fn resolve_context_n_ctx(
    budget: &dyn InferenceStateBudget,
    req: &ContextRequest,
    requested_n_ctx: u32,
) -> Result<(u32, StateAdmission)> {
    let admission = budget.admit(req)?;
    match &admission {
        StateAdmission::Accept { n_ctx } => {
            let effective = requested_n_ctx.min(*n_ctx).max(256);
            Ok((effective, admission))
        }
        StateAdmission::Negotiate {
            requested,
            offered_n_ctx,
        } => Err(Error::StateBudgetNegotiate {
            requested: *requested,
            offered_n_ctx: *offered_n_ctx,
            reason: format!(
                "re-request with context_tokens<={offered_n_ctx} (source={})",
                budget.budget_source()
            ),
        }),
    }
}

/// Deterministic context cap for CI (US-027).
pub struct FakeInferenceStateBudget {
    max_context_tokens: u32,
    allow_negotiate: bool,
    active: Mutex<u32>,
    events: Mutex<Vec<StateEvent>>,
}

impl FakeInferenceStateBudget {
    /// Create a deterministic per-request token-span cap with negotiation disabled.
    ///
    /// Concurrent calls share bookkeeping, but this fake does not impose an
    /// aggregate physical KV-memory/concurrent-session capacity.
    pub fn with_max_context(max_context_tokens: u32) -> Arc<Self> {
        Arc::new(Self {
            max_context_tokens,
            allow_negotiate: false,
            active: Mutex::new(0),
            events: Mutex::new(Vec::new()),
        })
    }

    /// Create a deterministic token-span cap offering explicit negotiation.
    ///
    /// Offers a context only when the prompt itself fits and the full request does
    /// not. A prompt that fills/exceeds the cap is rejected; no implicit truncation.
    /// This fake is not an aggregate KV-memory allocator.
    pub fn with_negotiate(max_context_tokens: u32) -> Arc<Self> {
        Arc::new(Self {
            max_context_tokens,
            allow_negotiate: true,
            active: Mutex::new(0),
            events: Mutex::new(Vec::new()),
        })
    }

    fn push(&self, ev: StateEvent) {
        if let Ok(mut g) = self.events.lock() {
            g.push(ev);
        }
    }
}

impl InferenceStateBudget for FakeInferenceStateBudget {
    fn budget_source(&self) -> &str {
        "fake_state"
    }

    fn max_context_tokens(&self) -> u32 {
        self.max_context_tokens
    }

    fn allow_negotiate(&self) -> bool {
        self.allow_negotiate
    }

    fn admit(&self, req: &ContextRequest) -> Result<StateAdmission> {
        let span = req.total_span();
        if span <= self.max_context_tokens {
            if let Ok(mut active) = self.active.lock() {
                *active = active.saturating_add(self.max_context_tokens);
            }
            let adm = StateAdmission::Accept {
                n_ctx: self.max_context_tokens,
            };
            self.push(StateEvent::Accept {
                prompt: req.prompt_tokens,
                max_new: req.max_new_tokens,
                n_ctx: self.max_context_tokens,
            });
            return Ok(adm);
        }
        if self.allow_negotiate && req.prompt_tokens < self.max_context_tokens {
            let offered = self.max_context_tokens;
            self.push(StateEvent::Negotiate {
                requested: span,
                offered,
            });
            return Ok(StateAdmission::Negotiate {
                requested: span,
                offered_n_ctx: offered,
            });
        }
        self.push(StateEvent::Reject {
            prompt: req.prompt_tokens,
            max_new: req.max_new_tokens,
            limit: self.max_context_tokens,
        });
        Err(Error::StateBudgetRejected {
            prompt_tokens: req.prompt_tokens,
            max_new_tokens: req.max_new_tokens,
            limit_tokens: self.max_context_tokens,
            reason: format!(
                "context span {span} exceeds limit {} (source={})",
                self.max_context_tokens,
                self.budget_source()
            ),
        })
    }

    fn release(&self, admission: &StateAdmission) {
        if let StateAdmission::Accept { n_ctx } = admission {
            if let Ok(mut active) = self.active.lock() {
                *active = active.saturating_sub(*n_ctx);
            }
            self.push(StateEvent::Release { n_ctx: *n_ctx });
        }
    }

    fn take_events(&self) -> Vec<StateEvent> {
        self.events
            .lock()
            .map(|mut g| std::mem::take(&mut *g))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fake_rejects_when_over_capacity() {
        let b = FakeMemoryBudget::with_capacity(100);
        let r = b.try_reserve(&MemoryEstimate::exact(60, "a")).unwrap();
        b.commit(r, "a"); // path key
        let err = b.try_reserve(&MemoryEstimate::exact(50, "b")).unwrap_err();
        assert!(matches!(err, Error::AdmissionRejected { .. }));
        let ev = b.take_events();
        assert!(ev
            .iter()
            .any(|e| matches!(e, AdmissionEvent::Reject { .. })));
    }

    #[test]
    fn fake_release_allows_retry() {
        let b = FakeMemoryBudget::with_capacity(100);
        let r = b.try_reserve(&MemoryEstimate::exact(80, "a")).unwrap();
        b.release(r);
        b.try_reserve(&MemoryEstimate::exact(80, "b")).unwrap();
    }

    #[test]
    fn state_budget_rejects_over_context() {
        let b = FakeInferenceStateBudget::with_max_context(128);
        let err = b
            .admit(&ContextRequest {
                prompt_tokens: 100,
                max_new_tokens: 50,
            })
            .unwrap_err();
        assert!(matches!(err, Error::StateBudgetRejected { .. }));
    }

    #[test]
    fn state_budget_negotiate_when_enabled() {
        let b = FakeInferenceStateBudget::with_negotiate(128);
        let adm = b
            .admit(&ContextRequest {
                prompt_tokens: 100,
                max_new_tokens: 50,
            })
            .unwrap();
        assert!(matches!(
            adm,
            StateAdmission::Negotiate {
                offered_n_ctx: 128,
                ..
            }
        ));
    }

    #[test]
    fn state_budget_accept_and_release() {
        let b = FakeInferenceStateBudget::with_max_context(128);
        let adm = b
            .admit(&ContextRequest {
                prompt_tokens: 32,
                max_new_tokens: 32,
            })
            .unwrap();
        b.release(&adm);
        let ev = b.take_events();
        assert!(ev.iter().any(|e| matches!(e, StateEvent::Accept { .. })));
        assert!(ev.iter().any(|e| matches!(e, StateEvent::Release { .. })));
    }
}
