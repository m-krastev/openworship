// Screenshots of the console in Show and Classic at 1280x800 and 1920x1080 with a song live.
//
//   node scripts/show-layout/shots.mjs [base] [outdir]
//
// Server on a COPY of the church data; replaces its service (build-service.mjs).
import { mkdirSync } from 'node:fs';
import { buildService } from './build-service.mjs';
import { sectionButtons } from '../../web/src/lib/showLayout.js';

const BASE = process.argv[2] || 'http://127.0.0.1:4503';
const OUT = process.argv[3] || 'show-layout-shots';
const PW = process.env.PW || '/private/tmp/claude-501/s/919150317624/scratchpad/pw/node_modules/playwright-core/index.mjs';
const CHROME = process.env.CHROME || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const { chromium } = await import(PW);
mkdirSync(OUT, { recursive: true });

const api = async (url, opts = {}) => {
  const r = await fetch(BASE + url, { headers: { 'Content-Type': 'application/json' }, ...opts });
  if (!r.ok) throw new Error(`${url}: ${r.status}`);
  return r.json();
};
await buildService(BASE, 25, 250);
const st = await api('/api/state');
const row = Math.max(0, st.service.findIndex((it, i) => i >= 3 && sectionButtons(it).length >= 3));
await api(`/api/service/${row}/select`, { method: 'POST', body: JSON.stringify({ live: true }) });
await api('/api/live/slide/2', { method: 'POST' });
await api('/api/layers/mask', { method: 'POST', body: JSON.stringify({ mode: 'normal' }) });

const browser = await chromium.launch({ executablePath: CHROME, headless: true });
for (const layout of ['show', 'classic']) {
  for (const [w, h] of [[1280, 800], [1920, 1080]]) {
    const ctx = await browser.newContext({ viewport: { width: w, height: h } });
    const page = await ctx.newPage();
    await page.addInitScript((l) => localStorage.setItem('ow_console_layout', l), layout);
    await page.goto(`${BASE}/control`);
    await page.waitForSelector('.workspace');
    await page.waitForTimeout(1200);
    const notice = page.locator('.display-notice button').last();
    if (await notice.isVisible().catch(() => false)) await notice.click();
    await page.waitForTimeout(300);
    const file = `${OUT}/${layout}-${w}x${h}.png`;
    await page.screenshot({ path: file });
    console.log(file);
    await ctx.close();
  }
}
await browser.close();
