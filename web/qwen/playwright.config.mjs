import { defineConfig } from '@playwright/test';
export default defineConfig({
  testDir: '.', testMatch: 'qwen.spec.mjs', timeout: 600000,
  retries: 0, workers: 1,
  use: { headless: true, launchOptions: { args: ['--disable-gpu'] } },
  webServer: [
    { command: 'node server.mjs', url: 'http://127.0.0.1:18766/',
      env: { PORT: '18766', QWEN_CROSS_ORIGIN_ISOLATION: '1' }, reuseExistingServer: false },
    { command: 'node server.mjs', url: 'http://127.0.0.1:18767/spiro/browser-chat/',
      env: { PORT: '18767', QWEN_CROSS_ORIGIN_ISOLATION: '0', QWEN_BASE_PATH: '/spiro/browser-chat/' }, reuseExistingServer: false },
  ],
  projects: [
    { name: 'plain-static', use: { browserName: 'chromium', baseURL: 'http://127.0.0.1:18767/spiro/browser-chat/' } },
    { name: 'isolated', use: { browserName: 'chromium', baseURL: 'http://127.0.0.1:18766/' } },
  ],
});
