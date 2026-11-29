import { BrowserChatEngine } from './engine.js';

const status = document.querySelector('#status');
const modelName = document.querySelector('#model-name');
const transcript = document.querySelector('#transcript');
const prompt = document.querySelector('#prompt');
const fileInput = document.querySelector('#model-file');
const load = document.querySelector('#load');
const unload = document.querySelector('#unload');
const send = document.querySelector('#send');
const reset = document.querySelector('#reset');
let engine = null;
let state = 'idle';
window.qwen = null;
window.qwenTurns = [];
document.body.dataset.ready = '0';

function controls(next) {
  state = next;
  const idle = next === 'idle', ready = next === 'ready';
  fileInput.disabled = !idle;
  load.disabled = !idle || !fileInput.files.length;
  unload.disabled = !ready;
  prompt.disabled = !ready;
  send.disabled = !ready;
  reset.disabled = !ready;
}

fileInput.addEventListener('change', () => {
  if (state !== 'idle') return;
  delete document.body.dataset.error;
  status.textContent = fileInput.files[0] ? 'File selected. Click Load model.' : 'Choose a local GGUF file to begin.';
  controls('idle');
});

load.addEventListener('click', async () => {
  if (state !== 'idle' || !fileInput.files[0]) return;
  controls('loading');
  status.textContent = 'Loading local model…';
  delete document.body.dataset.error;
  const selectedFile = fileInput.files[0];
  engine = new BrowserChatEngine({ preferredDevice: 'cpu' });
  window.qwen = engine;
  try {
    await engine.load(selectedFile);
    modelName.textContent = `Model: ${engine.info.metadata?.['general.name'] || selectedFile.name}`;
    status.textContent = `Ready on CPU · ${engine.threads} thread${engine.threads === 1 ? '' : 's'} · loaded in ${(engine.loadMs / 1000).toFixed(1)}s`;
    document.body.dataset.ready = '1';
    controls('ready');
  } catch (error) {
    // A failed WASM load can leave partial worker state. Retry with a fresh engine.
    let cleanupError = null;
    try { await engine.dispose(); } catch (failure) { cleanupError = failure; }
    if (!cleanupError) { engine = null; window.qwen = null; }
    status.textContent = `${error.message} ${cleanupError
      ? `Cleanup failed: ${cleanupError.message}. Reload this page before choosing another model.`
      : 'Choose a GGUF file and try again.'}`;
    document.body.dataset.error = String(error);
    document.body.dataset.ready = '0';
    controls(cleanupError ? 'closed' : 'idle');
  }
});

document.querySelector('form').addEventListener('submit', async event => {
  event.preventDefault();
  if (state !== 'ready' || !prompt.value.trim()) return;
  const text = prompt.value;
  controls('generating');
  const priorTranscript = transcript.textContent;
  transcript.textContent += `You: ${text}\nAssistant: `;
  try {
    const result = await engine.chat(text, token => { transcript.textContent += token; });
    window.qwenTurns.push(result);
    transcript.textContent += '\n\n';
    prompt.value = '';
    status.textContent = `CPU · ${engine.threads} thread${engine.threads === 1 ? '' : 's'} · ${(result.durationMs / 1000).toFixed(1)}s`;
  } catch (error) {
    transcript.textContent = priorTranscript;
    status.textContent = String(error);
  } finally { controls('ready'); }
});

reset.addEventListener('click', () => {
  if (state !== 'ready') return;
  engine.reset();
  transcript.textContent = '';
});

unload.addEventListener('click', async () => {
  if (state !== 'ready') return;
  controls('unloading');
  let failed = false;
  try {
    await engine.dispose();
    status.textContent = 'Model unloaded. Choose a local GGUF file to begin.';
    modelName.textContent = 'No model loaded.';
  } catch (error) {
    failed = true;
    status.textContent = `Could not finish unloading: ${error.message}. Reload this page before choosing another model.`;
  } finally {
    if (!failed) { engine = null; window.qwen = null; }
    window.qwenTurns = [];
    document.body.dataset.ready = '0';
    transcript.textContent = '';
    prompt.value = '';
    fileInput.value = '';
    controls(failed ? 'closed' : 'idle');
  }
});

controls('idle');
