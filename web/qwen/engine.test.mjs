import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { buildSite } from './build.mjs';
import { assert_story_events } from './test-events.mjs';

const output = await buildSite();
const { BrowserChatEngine } = await import(new URL('./dist/engine.js', import.meta.url));
const file = () => new File(['GGUFfixture'], 'another-chat-model.gguf');
function fakeRuntime() {
  return {
    calls: [], threads: 0,
    async loadModel(files, options) { this.calls.push(files); this.threads = options.n_threads; },
    getLoadedContextInfo() { return { metadata: { 'general.architecture': 'fixture' } }; },
    isMultithread() { return this.threads > 1; },
    getNumThreads() { return this.threads; },
    async createChatCompletion({ onData }) {
      onData({ choices: [{ delta: { content: 'fixture' }, finish_reason: 'stop' }] });
    },
    async exit() { this.exited = true; },
  };
}

test('US-026 static artifact contains pinned resources and no model', async () => {
  const manifest = JSON.parse(await readFile(new URL('./dist/build-manifest.json', import.meta.url)));
  assert.equal(manifest.runtime.version, '4.0.0');
  assert.equal(manifest.modelIncluded, false);
  assert.equal(manifest.files.length, 7);
  assert.ok(manifest.files.some(f => f.path.endsWith('.wasm') && f.bytes > 1_000_000));
  assert.ok(manifest.files.some(f => f.path.endsWith('/LICENCE')));
  assert.ok(manifest.files.every(f => !f.path.endsWith('.gguf') && !f.path.includes('node_modules')));
  for (const entry of manifest.files) {
    const bytes = await readFile(new URL('./dist/' + entry.path, import.meta.url));
    const { createHash } = await import('node:crypto');
    assert.equal(createHash('sha256').update(bytes).digest('hex'), entry.sha256);
  }
  assert.ok(output.endsWith('dist'));
  await assert.rejects(buildSite('/'), /Output must not overwrite source/);
});

test('US-026 any local GGUF File reaches the runtime; plain hosts use one thread', async () => {
  for (const isolated of [false, true]) {
    const runtime = fakeRuntime();
    const engine = new BrowserChatEngine({ isolated, createRuntime: () => runtime });
    const selected = file();
    const events = [];
    await engine.load(selected);
    events.push('local_file_loaded');
    assert.equal(runtime.calls[0][0], selected);
    assert.equal(engine.info.metadata['general.architecture'], 'fixture');
    assert.equal(engine.threads, isolated ? 4 : 1);
    assert.equal(engine.multithread, isolated);
    await engine.chat('hello');
    events.push('turn_completed');
    assert.deepEqual(engine.history.map(m => m.role), ['user', 'assistant']);
    const previous = engine.history;
    await assert.rejects(engine.chat('x'.repeat(2048)), /demo_context_limit/);
    assert.deepEqual(engine.history, previous);
    engine.reset();
    events.push('conversation_reset');
    assert.deepEqual(engine.history, []);
    await engine.dispose();
    assert.equal(runtime.exited, true);
    events.push('runtime_disposed');
    assert_story_events(events, ['local_file_loaded', 'turn_completed', 'conversation_reset', 'runtime_disposed']);
  }
});

test('US-026 invalid files do not reach WASM; failed runtimes can be disposed', async () => {
  const runtime = fakeRuntime();
  const engine = new BrowserChatEngine({ createRuntime: () => runtime });
  await assert.rejects(engine.load(new File([], 'empty.gguf')), /non-empty/);
  await assert.rejects(engine.load(new File(['wrong'], 'wrong.gguf')), /not a GGUF/);
  assert.equal(runtime.calls.length, 0);
  await engine.dispose();
  assert.equal(runtime.exited, true);
  const failing = fakeRuntime();
  failing.loadModel = async () => { throw new Error('fixture load failure'); };
  const failed = new BrowserChatEngine({ createRuntime: () => failing });
  await assert.rejects(failed.load(file()), /fixture load failure/);
  await failed.dispose();
  assert.equal(failing.exited, true);
  const retry = new BrowserChatEngine({ createRuntime: fakeRuntime });
  await retry.load(file());
  await retry.dispose();
});

test('US-026 duplicate actions are rejected while loading or generating', async () => {
  let release;
  const gate = new Promise(resolve => { release = resolve; });
  const runtime = fakeRuntime();
  runtime.loadModel = async function(files, options) {
    await gate; this.threads = options.n_threads;
  };
  const engine = new BrowserChatEngine({ createRuntime: () => runtime });
  const loading = engine.load(file());
  await assert.rejects(engine.load(file()), /already_loaded_or_busy/);
  assert.throws(() => engine.reset(), /busy/);
  await assert.rejects(engine.dispose(), /busy/);
  release(); await loading;
  let finish;
  runtime.createChatCompletion = async () => new Promise(resolve => { finish = resolve; });
  const generating = engine.chat('hello');
  await assert.rejects(engine.chat('second'), /not_ready_or_busy/);
  assert.throws(() => engine.reset(), /busy/);
  await assert.rejects(engine.dispose(), /busy/);
  finish(); await generating;
  await engine.dispose();
});
