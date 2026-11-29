import { Wllama } from './vendor/wllama/index.js';

const runtime = () => new Wllama({
  default: new URL('./vendor/wllama/wasm/wllama.wasm', import.meta.url).href,
});

// US-026: browser GGUF executor. The Rust ONNX executor remains separate.
export class BrowserChatEngine {
  #runtime;
  #messages = [];
  #busy = false;
  #loaded = false;
  #closed = false;

  constructor({ preferredDevice = 'auto', createRuntime = runtime,
    isolated = globalThis.crossOriginIsolated === true } = {}) {
    if (!['auto', 'cpu'].includes(preferredDevice)) {
      throw new Error(preferredDevice === 'webgpu' ? 'webgpu_not_implemented' : 'unknown preferredDevice');
    }
    this.device = 'cpu';
    this.settings = Object.freeze({ n_ctx: 2048, n_threads: isolated ? 4 : 1,
      n_gpu_layers: 0, seed: 42, n_parallel: 1, offload_kqv: false });
    this.generation = Object.freeze({ temperature: 0, seed: 42, max_tokens: 96,
      cache_prompt: false, chat_template_kwargs: { enable_thinking: false } });
    this.#runtime = createRuntime();
  }

  get history() { return structuredClone(this.#messages); }
  get busy() { return this.#busy; }

  async load(file) {
    if (this.#closed || this.#loaded || this.#busy) throw new Error('engine_already_loaded_or_busy');
    this.#busy = true;
    try {
      if (!(file instanceof Blob) || file.size === 0) throw new Error('Choose a non-empty GGUF file.');
      const magic = new Uint8Array(await file.slice(0, 4).arrayBuffer());
      if (magic.length !== 4 || String.fromCharCode(...magic) !== 'GGUF') {
        throw new Error('This file is not a GGUF model.');
      }
      const start = performance.now();
      // File extends Blob. Pass it directly; never upload or fetch the model.
      await this.#runtime.loadModel([file], this.settings);
      this.info = this.#runtime.getLoadedContextInfo();
      this.multithread = this.#runtime.isMultithread();
      this.threads = this.#runtime.getNumThreads();
      this.loadMs = performance.now() - start;
      this.#loaded = true;
    } finally {
      this.#busy = false;
    }
  }

  async chat(text, onToken = () => {}) {
    if (!this.#loaded || this.#busy || this.#closed) throw new Error('engine_not_ready_or_busy');
    if (!text.trim()) throw new Error('empty_message');
    const request = [...this.#messages, { role: 'user', content: text }];
    if (request.length > 15 || new TextEncoder().encode(JSON.stringify(request)).length > 1024) {
      throw new Error('demo_context_limit: start a new conversation');
    }
    this.#busy = true;
    const start = performance.now();
    let content = '', firstTokenMs = null, finishReason = null;
    try {
      await this.#runtime.createChatCompletion({
        ...this.generation, messages: request, stream: true,
        onData: chunk => {
          const choice = chunk.choices?.[0];
          const token = choice?.delta?.content ?? '';
          if (token) {
            firstTokenMs ??= performance.now() - start;
            content += token;
            onToken(token);
          }
          if (choice?.finish_reason) finishReason = choice.finish_reason;
        },
      });
      this.#messages = [...request, { role: 'assistant', content }];
      return { content, request: structuredClone(request), finishReason, firstTokenMs,
        durationMs: performance.now() - start, device: this.device };
    } finally {
      this.#busy = false;
    }
  }

  reset() {
    if (this.#busy || this.#closed) throw new Error('engine_busy_or_closed');
    this.#messages = [];
  }

  async dispose() {
    if (this.#busy) throw new Error('engine_busy');
    if (this.#closed) return;
    this.#busy = true;
    this.#closed = true;
    this.#loaded = false;
    try { await this.#runtime.exit(); }
    finally { this.#messages = []; this.#busy = false; }
  }
}
