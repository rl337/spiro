import { test, expect } from '@playwright/test';
import { assert_story_events } from './test-events.mjs';
import { createHash, randomInt } from 'node:crypto';
import { createReadStream } from 'node:fs';
import { stat, writeFile } from 'node:fs/promises';

test('US-026 picker handles invalid local files without a model request', async ({ page }) => {
  const requests = [];
  page.context().on('request', request => requests.push({ url: request.url(), method: request.method() }));
  await page.goto('./');
  await expect(page.locator('#load')).toBeDisabled();
  await expect(page.locator('#send')).toBeDisabled();
  await expect(page.locator('#model-name')).toHaveText('No model loaded.');
  await expect(page.locator('body')).toContainText('compatible GGUF chat model');
  await page.locator('#model-file').setInputFiles({ name: 'empty.gguf', mimeType: 'application/octet-stream', buffer: Buffer.alloc(0) });
  await page.locator('#load').click();
  await expect(page.locator('#status')).toContainText('non-empty');
  await expect(page.locator('#model-file')).toBeEnabled();
  await page.locator('#model-file').setInputFiles({ name: 'wrong.gguf', mimeType: 'application/octet-stream', buffer: Buffer.from('not GGUF') });
  await page.locator('#load').click();
  await expect(page.locator('#status')).toContainText('not a GGUF');
  await expect(page.locator('#load')).toBeEnabled();
  expect(requests.every(r => r.method === 'GET')).toBe(true);
  expect(requests.some(r => r.url.includes('/model.gguf'))).toBe(false);
});

test('US-026 local Qwen file chats offline on the staged static app', async ({ page, context, browser }, testInfo) => {
  test.skip(!process.env.SPIRO_QWEN_MODEL, 'Set SPIRO_QWEN_MODEL to opt in to a real-model run.');
  const modelPath = process.env.SPIRO_QWEN_MODEL;
  const hash = createHash('sha256');
  for await (const part of createReadStream(modelPath)) hash.update(part);
  const requests = [], errors = [], turns = [], events = [];
  const isolated = testInfo.project.name === 'isolated';
  const evidence = { runtime: '@wllama/wllama@4.0.0', browser: browser.version(),
    model: { bytes: (await stat(modelPath)).size, sha256: hash.digest('hex') }, requests, errors, turns, events };
  context.on('request', request => requests.push({ url: request.url(), method: request.method() }));
  page.on('pageerror', error => errors.push(String(error)));
  try {
    await page.goto('./');
    // Valid magic with an invalid body reaches the WASM loader, then recovers.
    await page.locator('#model-file').setInputFiles({ name: 'broken.gguf', mimeType: 'application/octet-stream', buffer: Buffer.from('GGUF') });
    await page.locator('#load').click();
    await expect(page.locator('#status')).toContainText('try again', { timeout: 30000 });
    await expect(page.locator('#model-file')).toBeEnabled();
    events.push('failed_load_disposed');
    await page.locator('#model-file').setInputFiles(modelPath);
    await page.locator('#load').click();
    await expect(page.locator('#load')).toBeDisabled();
    await expect(page.locator('#send')).toBeDisabled();
    await page.waitForFunction(() => document.body.dataset.ready === '1', null, { timeout: 240000 });
    events.push('local_file_loaded');
    await expect(page.locator('#model-name')).toContainText('Model: ');
    await expect(page.locator('#model-name')).not.toHaveText('No model loaded.');
    Object.assign(evidence, await page.evaluate(() => ({ settings: qwen.settings,
      threads: qwen.threads, multithread: qwen.multithread, isolated: crossOriginIsolated,
      architecture: qwen.info.metadata['general.architecture'] })));
    expect(evidence.isolated).toBe(isolated);
    expect(evidence.multithread).toBe(isolated);
    expect(evidence.threads).toBe(isolated ? 4 : 1);
    expect(evidence.architecture).toBe('qwen3');
    events.push(isolated ? 'observed_multithread' : 'observed_single_thread');
    const origin = new URL(page.url()).origin;
    expect(requests.every(r => r.method === 'GET' && (r.url.startsWith(origin + '/') || r.url.startsWith('blob:' + origin + '/')))).toBe(true);
    expect(requests.some(r => r.url.includes('/model.gguf'))).toBe(false);
    const wasm = requests.filter(r => r.url.endsWith('.wasm'));
    expect(wasm.length).toBeGreaterThan(0);
    expect(wasm.every(r => r.url.includes('/vendor/wllama/wasm/'))).toBe(true);
    await context.setOffline(true);
    const requestCount = requests.filter(r => r.url.startsWith(origin + '/')).length;
    const code = String(randomInt(1000, 10000));
    const prompts = [
      `Remember this: my secret code is ${code}. Reply with only the code. /no_think`,
      'What is my secret code plus one? Reply with only the resulting number. /no_think',
      'What was my original secret code? Reply with only that code. /no_think',
    ];
    for (const prompt of prompts) {
      await page.locator('#prompt').fill(prompt);
      await page.locator('#send').click();
      await page.waitForFunction(count => qwenTurns.length > count, turns.length, { timeout: 120000 });
      const turn = await page.evaluate(() => qwenTurns.at(-1));
      turns.push({ prompt, ...turn });
      expect(turn.device).toBe('cpu');
      expect(turn.firstTokenMs).toBeGreaterThan(0);
      expect(turn.finishReason).toBe('stop');
    }
    expect(turns[0].content.trim()).toBe(code);
    expect(turns[1].content.trim()).toMatch(new RegExp(`\\b${Number(code) + 1}[.!]?$`));
    expect(turns[2].content.trim()).toBe(code);
    events.push('offline_followups');
    await page.screenshot({ path: testInfo.outputPath('local-file-chat.png'), fullPage: true });
    await page.locator('#reset').click();
    await expect(page.locator('#transcript')).toBeEmpty();
    expect(await page.evaluate(() => qwen.history)).toEqual([]);
    await page.locator('#prompt').fill('What is my secret code? If I have not told you in this conversation, say UNKNOWN. /no_think');
    await page.locator('#send').click();
    await page.waitForFunction(() => qwenTurns.length === 4, null, { timeout: 120000 });
    const reset = await page.evaluate(() => qwenTurns.at(-1));
    evidence.reset = reset;
    expect(reset.request).toHaveLength(1);
    expect(JSON.stringify(reset.request)).not.toContain(code);
    expect(reset.content.trim().length).toBeGreaterThan(0);
    expect(reset.content).not.toContain(code);
    events.push('reset_cleared_history');
    expect(requests.filter(r => r.url.startsWith(origin + '/'))).toHaveLength(requestCount);
    expect(errors).toEqual([]);
    await page.locator('#unload').click();
    await expect(page.locator('#status')).toContainText('Model unloaded');
    await expect(page.locator('#model-name')).toHaveText('No model loaded.');
    await expect(page.locator('#model-file')).toBeEnabled();
    await expect(page.locator('#send')).toBeDisabled();
    expect(await page.evaluate(() => window.qwen)).toBeNull();
    events.push('model_unloaded');
    assert_story_events(events, ['failed_load_disposed', 'local_file_loaded',
      isolated ? 'observed_multithread' : 'observed_single_thread', 'offline_followups',
      'reset_cleared_history', 'model_unloaded']);
  } finally {
    const path = testInfo.outputPath('qwen-local-file-evidence.json');
    await writeFile(path, JSON.stringify(evidence, null, 2));
    await testInfo.attach('qwen-local-file-evidence', { path, contentType: 'application/json' });
    await page.evaluate(() => window.qwen?.dispose()).catch(() => {});
  }
});
