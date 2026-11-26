//! US-038: injected state budget, released when the client session ends.
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use uie_acceptance::{assert_story_events, StoryEventLog};
use uie_core::backend::Backend;
use uie_core::error::Result;
use uie_core::model::{InferenceExecutor, IoSpec, ModelLoader, ModelMetadata};
use uie_core::resource::InferenceStateBudget;
use uie_core::tensor::Tensor;
use uie_ipc::{ByteChannel, InProcessChannel, InferenceEngineHost, IpcMessage};
use uie_iv::uie::{AcceptanceEnvModule, ModelLoaderSet, OverrideFakeInferenceStateBudgetModule};
use uie_iv::{Binder, Injector, Module};
use uie_telemetry::ExecutionRecorder;

struct ProbeSet {
    source: Arc<Mutex<String>>,
    releases: Arc<AtomicUsize>,
}

impl ModelLoaderSet for ProbeSet {
    fn id(&self) -> &'static str {
        "us-038-probe"
    }

    fn loaders(&self) -> Vec<Box<dyn ModelLoader>> {
        vec![Box::new(ProbeLoader {
            source: Arc::clone(&self.source),
            releases: Arc::clone(&self.releases),
        })]
    }
}

struct InstallProbe {
    set: Arc<ProbeSet>,
}

impl Module for InstallProbe {
    fn install(&self, binder: &mut Binder) {
        binder.override_loader_set(Arc::clone(&self.set) as Arc<dyn ModelLoaderSet>);
    }
}

struct ProbeLoader {
    source: Arc<Mutex<String>>,
    releases: Arc<AtomicUsize>,
}

impl ModelLoader for ProbeLoader {
    fn format_id(&self) -> &str {
        "probe"
    }

    fn can_load(&self, _path: &Path) -> bool {
        true
    }

    fn load(&self, _path: &Path, _backend: &dyn Backend) -> Result<Box<dyn InferenceExecutor>> {
        Ok(Box::new(ProbeExecutor {
            releases: Arc::clone(&self.releases),
        }))
    }

    fn bind_inference_state_budget(&mut self, budget: Arc<dyn InferenceStateBudget>) {
        *self.source.lock().expect("probe source") = budget.budget_source().to_string();
    }
}

struct ProbeExecutor {
    releases: Arc<AtomicUsize>,
}

impl InferenceExecutor for ProbeExecutor {
    fn metadata(&self) -> &ModelMetadata {
        static META: std::sync::OnceLock<ModelMetadata> = std::sync::OnceLock::new();
        META.get_or_init(|| ModelMetadata {
            name: "probe".into(),
            format: "probe".into(),
            ops: 0,
        })
    }

    fn inputs(&self) -> &[IoSpec] {
        &[]
    }

    fn outputs(&self) -> &[IoSpec] {
        &[]
    }

    fn infer(&self, _inputs: &[Tensor], _telemetry: &mut ExecutionRecorder) -> Result<Vec<Tensor>> {
        Ok(Vec::new())
    }

    fn release_inference_state(&self) {
        self.releases.fetch_add(1, Ordering::SeqCst);
    }
}

fn infer(path: &Path) -> IpcMessage {
    IpcMessage::Infer {
        request_id: "us-038".into(),
        model_path: path.display().to_string(),
        inputs: Vec::new(),
    }
}

#[test]
fn us_038_injector_stamps_budget_and_channel_releases_once() {
    let mut log = StoryEventLog::new("US-038");
    let source = Arc::new(Mutex::new(String::new()));
    let releases = Arc::new(AtomicUsize::new(0));
    let set = Arc::new(ProbeSet {
        source: Arc::clone(&source),
        releases: Arc::clone(&releases),
    });
    let inj = Injector::from_modules(&[
        &AcceptanceEnvModule,
        &OverrideFakeInferenceStateBudgetModule {
            max_context_tokens: 512,
            allow_negotiate: false,
        },
        &InstallProbe { set },
    ])
    .expect("injector");
    let loaders = inj.loaders();
    assert_eq!(source.lock().expect("source").as_str(), "fake_state");
    log.record("state_budget_bound_on_loader");

    let dir = tempfile::tempdir().expect("tempdir");
    let model = dir.path().join("probe.gguf");
    std::fs::write(&model, b"probe").expect("model file");

    let mut channel = InProcessChannel::new(InferenceEngineHost::new(loaders));
    for _ in 0..2 {
        let reply = channel.roundtrip(&infer(&model)).expect("roundtrip");
        assert!(
            matches!(reply, IpcMessage::InferResult { .. }),
            "probe infer failed: {reply:?}"
        );
    }
    assert_eq!(
        releases.load(Ordering::SeqCst),
        0,
        "mid-session must keep state"
    );
    drop(channel);
    assert_eq!(releases.load(Ordering::SeqCst), 1);
    log.record("connection_releases_kept_state");
    assert_story_events(
        &log,
        &[
            "state_budget_bound_on_loader",
            "connection_releases_kept_state",
        ],
    );
}

#[cfg(unix)]
#[test]
fn us_038_unix_connection_releases_on_disconnect() {
    let mut log = StoryEventLog::new("US-038");
    let releases = Arc::new(AtomicUsize::new(0));
    let loader = ProbeLoader {
        source: Arc::new(Mutex::new(String::new())),
        releases: Arc::clone(&releases),
    };
    let dir = tempfile::tempdir().expect("tempdir");
    let model = dir.path().join("probe.gguf");
    std::fs::write(&model, b"probe").expect("model file");
    let sock = dir.path().join("uie-038.sock");

    let host = InferenceEngineHost::new(vec![Box::new(loader)]);
    let listener = uie_ipc::UnixListenerChannel::bind(&sock, host).expect("bind");
    let server = thread::spawn(move || listener.serve_one().expect("serve_one"));

    let mut client = uie_ipc::UnixSocketChannel::connect(&sock).expect("connect");
    let reply = client.roundtrip(&infer(&model)).expect("infer");
    assert!(matches!(reply, IpcMessage::InferResult { .. }));
    drop(client);
    server.join().expect("server");
    assert_eq!(releases.load(Ordering::SeqCst), 1);
    log.record("connection_releases_kept_state");
    assert_story_events(&log, &["connection_releases_kept_state"]);
}
