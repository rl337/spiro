//! US-037: one admitted completion context, prefix reuse, unknown draft tokens.
use uie_acceptance::{assert_story_events, StoryEventLog};
use uie_core::completion_session::{begin_turn, commit_cold, commit_warm, release_held, TurnStart};
use uie_core::resource::{FakeInferenceStateBudget, InferenceStateBudget, StateEvent};
use uie_core::Error;
use uie_telemetry::InferMetrics;

fn ids(n: i32) -> Vec<i32> {
    (1..=n).collect()
}

#[test]
fn us_037_one_admission_prefix_reuse_and_single_release() {
    let mut log = StoryEventLog::new("US-037");
    let budget = FakeInferenceStateBudget::with_max_context(512);
    let mut held = None;

    let TurnStart::Cold {
        n_ctx,
        admission,
        prefill_tokens,
        previous,
    } = begin_turn(&mut held, budget.as_ref(), &ids(4), 512, 8).expect("cold")
    else {
        panic!("first turn is cold");
    };
    assert!(previous.is_none());
    assert_eq!(prefill_tokens, 4);
    held = Some(commit_cold(admission, n_ctx, 512, &ids(4), &[90, 91]));
    log.record("kept_context_one_admission");

    let mut extended = ids(4);
    extended.extend_from_slice(&[90, 91, 7]);
    let TurnStart::Warm {
        n_ctx: warm_ctx,
        reuse,
    } = begin_turn(&mut held, budget.as_ref(), &extended, 512, 8).expect("warm")
    else {
        panic!("extension stays on the same admission");
    };
    assert_eq!(warm_ctx, n_ctx);
    assert_eq!(reuse.reused_prefix_tokens, 6);
    assert_eq!(reuse.prefill_tokens, 1);
    commit_warm(held.as_mut().unwrap(), &extended, &[8]);
    log.record("kept_context_prefix_reuse");

    let mut metrics = InferMetrics::default();
    metrics.record_completion_window(
        warm_ctx,
        reuse.reused_prefix_tokens,
        reuse.prefill_tokens,
        Some(held.as_ref().unwrap().cached_tokens().len() as u32),
    );
    assert_eq!(metrics.admitted_n_ctx, Some(warm_ctx));
    assert_eq!(metrics.reused_prefix_tokens, Some(6));
    assert_eq!(metrics.prefill_tokens, Some(1));
    assert_eq!(metrics.cached_tokens, Some(8));
    assert!(metrics.accepted_draft_tokens.is_none());
    log.record("kept_context_draft_tokens_unknown");

    let err = begin_turn(&mut held, budget.as_ref(), &ids(400), 512, 200).unwrap_err();
    assert!(matches!(err, Error::StateBudgetRejected { .. }));
    assert!(held.is_some(), "reject must leave the kept context");
    log.record("kept_context_reject_without_release");

    release_held(&mut held, budget.as_ref());
    release_held(&mut held, budget.as_ref());
    let events = budget.take_events();
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, StateEvent::Accept { .. }))
            .count(),
        1
    );
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, StateEvent::Release { .. }))
            .count(),
        1
    );
    log.record("kept_context_release_once");

    assert_story_events(
        &log,
        &[
            "kept_context_one_admission",
            "kept_context_prefix_reuse",
            "kept_context_draft_tokens_unknown",
            "kept_context_reject_without_release",
            "kept_context_release_once",
        ],
    );
}

#[test]
fn us_037_legacy_metrics_json_leaves_new_counters_unknown() {
    let mut log = StoryEventLog::new("US-037");
    let legacy = r#"{"prompt_tokens":3,"completion_tokens":1,"ttft_ms":1.0,"prefill_ms":2.0,"decode_ms":3.0,"total_ms":4.0,"cpu_time_ms":5.0,"gpu_time_ms":null,"decode_tokens_per_sec":null,"overall_tokens_per_sec":null}"#;
    let parsed: InferMetrics = serde_json::from_str(legacy).expect("legacy metrics");
    assert!(parsed.reused_prefix_tokens.is_none());
    assert!(parsed.prefill_tokens.is_none());
    assert!(parsed.cached_tokens.is_none());
    assert!(parsed.admitted_n_ctx.is_none());
    assert!(parsed.accepted_draft_tokens.is_none());
    log.record("kept_context_draft_tokens_unknown");
    assert_story_events(&log, &["kept_context_draft_tokens_unknown"]);
}
