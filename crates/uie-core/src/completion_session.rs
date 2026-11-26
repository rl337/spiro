//! One kept completion context: a single admission, prefix reuse, one sequence.
//!
//! Llama KV lives in `uie-loader-gguf`. This module is the budget and token
//! ledger that decides whether the next prompt extends that context (US-037).

use crate::error::{Error, Result};
use crate::resource::{
    resolve_context_n_ctx, ContextRequest, InferenceStateBudget, StateAdmission,
};

/// How much of the kept token cache matches the next prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrefixReuse {
    /// Leading tokens already resident in the cache.
    pub reused_prefix_tokens: u32,
    /// First prompt position that must be decoded.
    pub prefill_start: u32,
    /// Prompt tokens to decode. Zero means the prompt is already resident.
    pub prefill_tokens: u32,
}

/// Longest token prefix shared by the cache and the next prompt.
pub fn prefix_reuse(cached: &[i32], prompt: &[i32]) -> PrefixReuse {
    let reused = cached
        .iter()
        .zip(prompt.iter())
        .take_while(|(cached_id, prompt_id)| cached_id == prompt_id)
        .count() as u32;
    let prompt_len = u32::try_from(prompt.len()).unwrap_or(u32::MAX);
    PrefixReuse {
        reused_prefix_tokens: reused,
        prefill_start: reused,
        prefill_tokens: prompt_len.saturating_sub(reused),
    }
}

/// What the caller must do before decoding this turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TurnStart {
    /// Create a context of `n_ctx`. Release `previous` after dropping its KV.
    Cold {
        n_ctx: u32,
        admission: StateAdmission,
        prefill_tokens: u32,
        previous: Option<HeldCompletion>,
    },
    /// Decode on the context already held. Do not admit again.
    Warm { n_ctx: u32, reuse: PrefixReuse },
}

/// One admitted context and the token ids resident in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldCompletion {
    admission: StateAdmission,
    n_ctx: u32,
    context_tokens: u32,
    cached: Vec<i32>,
}

impl HeldCompletion {
    pub fn n_ctx(&self) -> u32 {
        self.n_ctx
    }

    pub fn context_tokens(&self) -> u32 {
        self.context_tokens
    }

    pub fn cached_tokens(&self) -> &[i32] {
        &self.cached
    }

    pub fn admission(&self) -> &StateAdmission {
        &self.admission
    }
}

/// Plan the next turn against an optional kept context.
///
/// A warm turn does not admit again. A prompt that does not fit the admitted
/// window is [`Error::StateBudgetRejected`] and leaves the hold in place.
/// Changing `context_tokens` returns [`TurnStart::Cold`] with the previous
/// hold in `previous` — the caller releases that admission after dropping KV.
pub fn begin_turn(
    held: &mut Option<HeldCompletion>,
    budget: &dyn InferenceStateBudget,
    prompt: &[i32],
    context_tokens: u32,
    max_new_tokens: u32,
) -> Result<TurnStart> {
    if prompt.is_empty() {
        return Err(Error::Runtime("empty prompt tokens".into()));
    }
    let prompt_tokens = u32::try_from(prompt.len()).unwrap_or(u32::MAX);
    let span = prompt_tokens.saturating_add(max_new_tokens);

    if let Some(existing) = held.as_ref() {
        if existing.context_tokens == context_tokens {
            if span > existing.n_ctx {
                return Err(Error::StateBudgetRejected {
                    prompt_tokens,
                    max_new_tokens,
                    limit_tokens: existing.n_ctx,
                    reason: format!(
                        "kept context span {span} exceeds admitted n_ctx {}",
                        existing.n_ctx
                    ),
                });
            }
            return Ok(TurnStart::Warm {
                n_ctx: existing.n_ctx,
                reuse: prefix_reuse(&existing.cached, prompt),
            });
        }
    }

    let (n_ctx, admission) = resolve_context_n_ctx(
        budget,
        &ContextRequest {
            prompt_tokens,
            max_new_tokens,
        },
        context_tokens,
    )?;
    if span > n_ctx {
        budget.release(&admission);
        return Err(Error::StateBudgetRejected {
            prompt_tokens,
            max_new_tokens,
            limit_tokens: n_ctx,
            reason: format!("prompt span {span} exceeds admitted n_ctx {n_ctx}"),
        });
    }
    let previous = held.take();
    Ok(TurnStart::Cold {
        n_ctx,
        admission,
        prefill_tokens: prompt_tokens,
        previous,
    })
}

pub fn commit_cold(
    admission: StateAdmission,
    n_ctx: u32,
    context_tokens: u32,
    prompt: &[i32],
    generated: &[i32],
) -> HeldCompletion {
    HeldCompletion {
        admission,
        n_ctx,
        context_tokens,
        cached: join_tokens(prompt, generated),
    }
}

pub fn commit_warm(held: &mut HeldCompletion, prompt: &[i32], generated: &[i32]) {
    held.cached = join_tokens(prompt, generated);
}

/// Release the admission once. A second call is a no-op.
pub fn release_held(held: &mut Option<HeldCompletion>, budget: &dyn InferenceStateBudget) {
    if let Some(done) = held.take() {
        budget.release(&done.admission);
    }
}

fn join_tokens(prompt: &[i32], generated: &[i32]) -> Vec<i32> {
    let mut cached = Vec::with_capacity(prompt.len() + generated.len());
    cached.extend_from_slice(prompt);
    cached.extend_from_slice(generated);
    cached
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resource::{FakeInferenceStateBudget, StateEvent};

    fn prompt(n: usize) -> Vec<i32> {
        (1..=n as i32).collect()
    }

    #[test]
    fn warm_turn_reuses_prefix_and_holds_one_admission() {
        let budget = FakeInferenceStateBudget::with_max_context(512);
        let mut held = None;
        let start = begin_turn(&mut held, budget.as_ref(), &prompt(4), 512, 8).unwrap();
        let TurnStart::Cold {
            n_ctx,
            admission,
            prefill_tokens,
            previous,
        } = start
        else {
            panic!("first turn is cold");
        };
        assert!(previous.is_none());
        assert_eq!(prefill_tokens, 4);
        held = Some(commit_cold(admission, n_ctx, 512, &prompt(4), &[9, 9]));

        let start = begin_turn(&mut held, budget.as_ref(), &prompt(4), 512, 8).unwrap();
        let TurnStart::Warm { reuse, .. } = start else {
            panic!("same window is warm");
        };
        assert_eq!(reuse.reused_prefix_tokens, 4);
        assert_eq!(reuse.prefill_tokens, 0);

        let extended = {
            let mut ids = prompt(4);
            ids.extend_from_slice(&[9, 9, 3]);
            ids
        };
        let start = begin_turn(&mut held, budget.as_ref(), &extended, 512, 8).unwrap();
        let TurnStart::Warm { reuse, .. } = start else {
            panic!("extension is warm");
        };
        assert_eq!(reuse.reused_prefix_tokens, 6);
        assert_eq!(reuse.prefill_start, 6);
        assert_eq!(reuse.prefill_tokens, 1);
        commit_warm(held.as_mut().unwrap(), &extended, &[7]);

        let events = budget.take_events();
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e, StateEvent::Accept { .. }))
                .count(),
            1
        );
        assert!(!events
            .iter()
            .any(|e| matches!(e, StateEvent::Release { .. })));
    }

    #[test]
    fn over_window_rejects_without_releasing() {
        let budget = FakeInferenceStateBudget::with_max_context(512);
        let mut held = None;
        let TurnStart::Cold {
            n_ctx, admission, ..
        } = begin_turn(&mut held, budget.as_ref(), &prompt(4), 256, 8).unwrap()
        else {
            panic!("cold");
        };
        held = Some(commit_cold(admission, n_ctx, 256, &prompt(4), &[]));
        let err = begin_turn(&mut held, budget.as_ref(), &prompt(300), 256, 8).unwrap_err();
        assert!(matches!(err, Error::StateBudgetRejected { .. }));
        assert!(held.is_some());
        release_held(&mut held, budget.as_ref());
        release_held(&mut held, budget.as_ref());
        let events = budget.take_events();
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e, StateEvent::Release { .. }))
                .count(),
            1
        );
    }

    #[test]
    fn cold_prompt_over_requested_window_releases_the_new_admission() {
        let budget = FakeInferenceStateBudget::with_max_context(512);
        let mut held = None;
        let err = begin_turn(&mut held, budget.as_ref(), &prompt(300), 256, 8).unwrap_err();
        assert!(matches!(err, Error::StateBudgetRejected { .. }));
        assert!(held.is_none());
        let events = budget.take_events();
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e, StateEvent::Accept { .. }))
                .count(),
            1
        );
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e, StateEvent::Release { .. }))
                .count(),
            1
        );
    }
}
