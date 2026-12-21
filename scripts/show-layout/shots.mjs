// Screenshots of the console in Show and Classic at 1280x800 and 1920x1080 with a song live,
// plus Show at 1280x800 with the library drawer open (a song in its Preview).
//
//   node scripts/show-layout/shots.mjs [base] [outdir]
//   LANGS=en,bg node scripts/show-layout/shots.mjs ...   (one set per console language; the
//                                                         language setting is put back after)
//   OVERLAYS=4 (default): overlays made for the shots and deleted after.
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

const settings0 = await api('/api/settings');
// A few overlays, so Show's compact overlay list sits under the Next card as it would in use.
const OVERLAYS = Number(process.env.OVERLAYS ?? 4);
const ovIds = Array.from({ length: OVERLAYS }, (_, i) => `o-shots-${i + 1}`);
for (const [i, id] of ovIds.entries()) {
  await api(`/api/overlays/${id}`, { method: 'PUT', body: JSON.stringify({ id, name: `Overlay ${i + 1}`, items: [], obs: false, hide_when_done: false }) });
}
const LANGS = process.env.LANGS ? process.env.LANGS.split(',') : [null];
const browser = await chromium.launch({ executablePath: CHROME, headless: true });
for (const lang of LANGS) {
  if (lang) await api('/api/settings', { method: 'PUT', body: JSON.stringify({ ...settings0, language: lang }) });
  const sfx = lang ? `-${lang}` : '';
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
      const file = `${OUT}/${layout}-${w}x${h}${sfx}.png`;
      await page.screenshot({ path: file });
      console.log(file);
      if (layout === 'show' && w === 1280) {
        // The drawer with a song in its Preview (its toolbar has the "Edit song" button).
        await page.locator('.show-lib-btn').click();
        await page.waitForSelector('.show-drawer .library-panel .compact-row');
        await page.locator('.show-drawer .library-panel .compact-row').first().dblclick();
        await page.waitForTimeout(800);
        const f2 = `${OUT}/${layout}-drawer-${w}x${h}${sfx}.png`;
        await page.screenshot({ path: f2 });
        console.log(f2);
      }
      await ctx.close();
    }
  }
}
if (LANGS[0]) await api('/api/settings', { method: 'PUT', body: JSON.stringify(settings0) });
for (const id of ovIds) await fetch(`${BASE}/api/overlays/${id}`, { method: 'DELETE' });
await browser.close();
