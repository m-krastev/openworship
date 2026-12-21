// End-to-end and visual checks of the console, the projector page and the stage view.
//
//   npm run test:e2e                         build the web UI, start the server, run everything
//   npx playwright test --project=bg-1280    one language and screen size
//   npx playwright test --update-snapshots   accept new screenshots after an intended change
//
// The server is the cargo debug build on a synthetic data folder (e2e/server.mjs), never the
// real OpenLP data. Everything runs in one worker: the tests share one server, whose Live,
// service and settings each test puts back (e2e/helpers.js).
import { defineConfig } from '@playwright/test';

const PORT = process.env.OW_E2E_PORT || '4404';
const sizes = { 1280: { width: 1280, height: 800 }, 1920: { width: 1920, height: 1080 } };

export default defineConfig({
  testDir: 'e2e',
  outputDir: 'e2e/.results',
  snapshotPathTemplate: '{testDir}/__screenshots__/{projectName}/{arg}{ext}',
  workers: 1,
  fullyParallel: false,
  retries: 0,
  timeout: 45_000,
  reporter: [['list']],
  expect: {
    timeout: 6_000,
    // Fonts and anti-aliasing differ a little between runs and machines.
    toHaveScreenshot: { maxDiffPixelRatio: 0.015, threshold: 0.25, animations: 'disabled', caret: 'hide' }
  },
  use: {
    baseURL: `http://127.0.0.1:${PORT}`,
    browserName: 'chromium',
    headless: true,
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure'
  },
  projects: [
    { name: 'en-1280', use: { lang: 'en', viewport: sizes[1280] } },
    { name: 'bg-1280', use: { lang: 'bg', viewport: sizes[1280] } },
    { name: 'en-1920', use: { lang: 'en', viewport: sizes[1920] } },
    { name: 'bg-1920', use: { lang: 'bg', viewport: sizes[1920] } }
  ],
  webServer: {
    command: 'node e2e/server.mjs',
    url: `http://127.0.0.1:${PORT}/api/info`,
    reuseExistingServer: false,
    timeout: 600_000,
    stdout: 'pipe',
    stderr: 'pipe'
  }
});
