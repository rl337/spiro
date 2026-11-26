//! Cold versus kept-context timings for US-037 and US-038.
//!
//! Prefill time is the comparison. A warm turn is not an [US-028] EligibleWin:
//! cold and warm are different workloads, and that bracket scores decode tok/s.

use std::path::Path;
use std::sync::Arc;

use uie_core::error::Result;
use uie_core::model::InferenceExecutor;
use uie_core::resource::UnlimitedInferenceStateBudget;
use uie_telemetry::{ExecutionRecorder, InferMetrics};

use crate::complete::{complete_with_engine_budgeted, CompleteOptions, GgufCompletionSession};
use crate::engine::GgufEngine;
use crate::gpu::GgufGpuOffload;
use crate::model::{prompt_tensor, GgufLlmExecutor};

const MAX_NEW: u32 = 8;

#[derive(Debug, Clone)]
pub struct BenchSample {
    pub story: &'static str,
    pub label: &'static str,
    pub metrics: InferMetrics,
}

#[derive(Debug, Clone)]
pub struct BenchReport {
    pub gpu_layers: u32,
    pub release_resets_prefix: bool,
    pub samples: Vec<BenchSample>,
}

/// Load `path` twice (session engine, then the connection executor).
/// Each timed row is one completion; model load is not inside `prefill_ms`.
pub fn run_prefix_bench(
    path: &Path,
    offload: GgufGpuOffload,
    repeats: usize,
) -> Result<BenchReport> {
    let repeats = repeats.max(1);
    let prompt = bench_prompt();
    let context_tokens = 8192;
    let opts = CompleteOptions {
        max_new_tokens: MAX_NEW,
        // Long enough that prefill compute shows up beside CUDA graph overhead.
        context_tokens,
        temperature: 0.0,
    };
    let budget = UnlimitedInferenceStateBudget;
    let mut samples = Vec::new();

    // llama.cpp allows one backend per process. Drop this engine before the executor loads another.
    {
        let engine = GgufEngine::load_with_offload(path, offload)?;
        // Graph capture on the first context is not the prefill we are comparing.
        let _warmup = complete_with_engine_budgeted(&engine, &prompt, &opts, &budget)?;
        for _ in 0..repeats {
            let result = complete_with_engine_budgeted(&engine, &prompt, &opts, &budget)?;
            samples.push(BenchSample {
                story: "US-037",
                label: "cold",
                metrics: result.metrics,
            });
        }

        let mut session = GgufCompletionSession::open(&engine, opts, &budget);
        let _prime = session.turn(&prompt)?;
        for _ in 0..repeats {
            let result = session.turn(&prompt)?;
            samples.push(BenchSample {
                story: "US-037",
                label: "warm",
                metrics: result.metrics,
            });
        }
        session.close();
    }

    let mut exec = GgufLlmExecutor::from_path_with_offload(
        path,
        MAX_NEW as usize,
        Arc::new(UnlimitedInferenceStateBudget),
        offload,
    )?;
    exec.set_context_tokens(context_tokens);
    let tensor = prompt_tensor(&prompt, prompt.len() + 1)?;
    {
        let mut rec = ExecutionRecorder::new("warmup");
        exec.infer(std::slice::from_ref(&tensor), &mut rec)?;
    }
    exec.release_inference_state();
    let mut release_resets_prefix = true;
    for _ in 0..repeats {
        samples.push(take_exec(&exec, &tensor, "cold")?);
        samples.push(take_exec(&exec, &tensor, "warm")?);
        exec.release_inference_state();
        let released = take_exec(&exec, &tensor, "released")?;
        if released.metrics.reused_prefix_tokens.unwrap_or(1) != 0 {
            release_resets_prefix = false;
        }
        samples.push(released);
        exec.release_inference_state();
    }

    Ok(BenchReport {
        gpu_layers: offload.n_gpu_layers,
        release_resets_prefix,
        samples,
    })
}

fn take_exec(
    exec: &GgufLlmExecutor,
    prompt: &uie_core::tensor::Tensor,
    label: &'static str,
) -> Result<BenchSample> {
    let mut rec = ExecutionRecorder::new(label);
    exec.infer(std::slice::from_ref(prompt), &mut rec)?;
    Ok(BenchSample {
        story: "US-038",
        label,
        metrics: rec.metrics_mut().clone(),
    })
}

/// A few thousand tokens, so a cold prefill is more than one CUDA launch.
fn bench_prompt() -> String {
    let sentence = "The kept context should prefill only the suffix when the next turn continues the same tokens. ";
    let mut s = String::new();
    while s.len() + sentence.len() < 12_000 {
        s.push_str(sentence);
    }
    s
}

pub fn format_bench_report(report: &BenchReport) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "gpu_layers={}\n",
        report.gpu_layers
    ));
    out.push_str(
        "story   case      prefill_ms  prefill_tok  reused  ttft_ms  decode_tps  total_ms\n",
    );
    for sample in &report.samples {
        let m = &sample.metrics;
        out.push_str(&format!(
            "{:<7} {:<9} {:>10.2}  {:>11}  {:>6}  {:>7}  {:>10}  {:>8.2}\n",
            sample.story,
            sample.label,
            m.prefill_ms,
            fmt_opt_u32(m.prefill_tokens),
            fmt_opt_u32(m.reused_prefix_tokens),
            fmt_opt_f64(m.ttft_ms),
            fmt_opt_f64(m.decode_tokens_per_sec),
            m.total_ms,
        ));
    }
    out.push('\n');
    for story in ["US-037", "US-038"] {
        let cold = median_prefill(report, story, "cold");
        let warm = median_prefill(report, story, "warm");
        let ratio = match (cold, warm) {
            (Some(c), Some(w)) if c > 0.0 => format!("{:.3}", w / c),
            _ => "n/a".into(),
        };
        out.push_str(&format!(
            "{story} median prefill_ms cold={} warm={} warm/cold={ratio}\n",
            fmt_opt_f64(cold),
            fmt_opt_f64(warm),
        ));
    }
    out.push_str(&format!(
        "US-038 release_resets_prefix: {}\n",
        if report.release_resets_prefix {
            "yes"
        } else {
            "no"
        }
    ));
    out
}

fn median_prefill(report: &BenchReport, story: &str, label: &str) -> Option<f64> {
    let mut xs: Vec<f64> = report
        .samples
        .iter()
        .filter(|s| s.story == story && s.label == label)
        .map(|s| s.metrics.prefill_ms)
        .collect();
    if xs.is_empty() {
        return None;
    }
    xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mid = xs.len() / 2;
    Some(if xs.len() % 2 == 0 {
        (xs[mid - 1] + xs[mid]) / 2.0
    } else {
        xs[mid]
    })
}

fn fmt_opt_u32(v: Option<u32>) -> String {
    v.map(|n| n.to_string()).unwrap_or_else(|| "-".into())
}

fn fmt_opt_f64(v: Option<f64>) -> String {
    v.map(|n| format!("{n:.2}")).unwrap_or_else(|| "-".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metrics(prefill_ms: f64, prefill_tokens: u32, reused: u32) -> InferMetrics {
        InferMetrics {
            prefill_ms,
            prefill_tokens: Some(prefill_tokens),
            reused_prefix_tokens: Some(reused),
            ttft_ms: Some(prefill_ms),
            decode_tokens_per_sec: Some(20.0),
            total_ms: prefill_ms + 10.0,
            ..InferMetrics::default()
        }
    }

    #[test]
    fn report_names_both_stories_and_the_release_check() {
        let cold = metrics(120.0, 400, 0);
        let warm = metrics(4.0, 0, 400);
        let report = BenchReport {
            gpu_layers: 99,
            release_resets_prefix: true,
            samples: vec![
                BenchSample {
                    story: "US-037",
                    label: "cold",
                    metrics: cold.clone(),
                },
                BenchSample {
                    story: "US-037",
                    label: "warm",
                    metrics: warm.clone(),
                },
                BenchSample {
                    story: "US-038",
                    label: "cold",
                    metrics: cold,
                },
                BenchSample {
                    story: "US-038",
                    label: "warm",
                    metrics: warm,
                },
                BenchSample {
                    story: "US-038",
                    label: "released",
                    metrics: metrics(118.0, 410, 0),
                },
            ],
        };
        let text = format_bench_report(&report);
        assert!(text.contains("US-037"), "{text}");
        assert!(text.contains("US-038"), "{text}");
        assert!(text.contains("warm/cold=0.033"), "{text}");
        assert!(text.contains("release_resets_prefix: yes"), "{text}");
    }
}
