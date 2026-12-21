// Show vs Classic console cost with Chrome's CPU throttled 4x (CDP Emulation.setCPUThrottlingRate),
// a stand-in for the church's ThinkPad X200s.
//
//   node scripts/show-layout/perf.mjs [base] [out.json]
//
// Server on a COPY of the church data; replaces its service with ~25 songs / ~250 slides.
// For each layout (VARIANTS, default classic,show), RUNS (default 3) runs of:
//   load    page load until the service is on screen (Show: every item block; Classic: every
//           service row) and the live monitor is drawn, then one more frame. Wall time from
//           navigation start, plus CDP main-thread totals (Task/Script/Layout/Style), DOM nodes
//           and JS heap at that point.
//   scroll  scrolling the whole service from top to bottom, 240 px a frame (Show: the slide grid;
//           Classic: the service manager with every item expanded, OpenLP's whole-service view):
//           wall time, frames, mean/max frame and frames over 50 ms, CDP main-thread total.
//   step    20 Live steps (ArrowDown/ArrowUp) 250 ms apart: main-thread, script and
//           layout + style time per step.
// Medians are printed as a table.
import { writeFileSync } from 'node:fs';
import { buildService } from './build-service.mjs';

const BASE = process.argv[2] || 'http://127.0.0.1:4503';
const OUT = process.argv[3] || 'show-layout-perf.json';
const RATE = Number(process.env.RATE || 4);
const RUNS = Number(process.env.RUNS || 3);
// show-no-cv: Show with any content-visibility forced off (kept for comparison; the app no longer uses it).
const VARIANTS = (process.env.VARIANTS || 'classic,show').split(',');
const PW = process.env.PW || '/private/tmp/claude-501/s/919150317624/scratchpad/pw/node_modules/playwright-core/index.mjs';
const CHROME = process.env.CHROME || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const { chromium } = await import(PW);

const api = async (url, opts = {}) => {
  const r = await fetch(BASE + url, { headers: { 'Content-Type': 'application/json' }, ...opts });
  if (!r.ok) throw new Error(`${url}: ${r.status}`);
  return r.json();
};
const built = await buildService(BASE, 25, 250);
console.log(`service: ${built.items} items, ${built.slides} slides; CPU throttled ${RATE}x`);

async function putSongLive() {
  await api('/api/service/0/select', { method: 'POST', body: JSON.stringify({ live: true }) });
  await api('/api/layers/mask', { method: 'POST', body: JSON.stringify({ mode: 'normal' }) });
}

const METRICS = ['TaskDuration', 'ScriptDuration', 'LayoutDuration', 'RecalcStyleDuration', 'Nodes', 'JSHeapUsedSize'];
async function metrics(cdp) {
  const { metrics: m } = await cdp.send('Performance.getMetrics');
  const o = {};
  for (const x of m) if (METRICS.includes(x.name)) o[x.name] = x.value;
  return o;
}
const ms = (s) => Math.round(s * 1000);

async function run(browser, variant) {
  const layout = variant === 'classic' ? 'classic' : 'show';
  const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 } });
  const page = await ctx.newPage();
  await page.addInitScript(
    ({ layout, n, noCv }) => {
      localStorage.setItem('ow_console_layout', layout);
      if (noCv) {
        document.addEventListener('DOMContentLoaded', () => {
          const s = document.createElement('style');
          s.textContent = '.show-block { content-visibility: visible !important; }';
          document.head.appendChild(s);
        });
      }
      // The first frame after the whole service and the live monitor are in the page.
      const ready = () =>
        layout === 'show'
          ? document.querySelectorAll('.show-block[data-row]').length >= n && document.querySelector('.show-side .monitor-box')
          : document.querySelectorAll('.service-panel .service-item-row').length >= n && document.querySelector('.live-panel .monitor-box');
      const poll = () => {
        if (ready()) requestAnimationFrame(() => requestAnimationFrame(() => (window.__owReady = performance.now())));
        else requestAnimationFrame(poll);
      };
      requestAnimationFrame(poll);
    },
    { layout, n: built.items, noCv: variant === 'show-no-cv' }
  );
  const cdp = await ctx.newCDPSession(page);
  await cdp.send('Performance.enable');
  await cdp.send('Emulation.setCPUThrottlingRate', { rate: RATE });

  await page.goto(`${BASE}/control`);
  await page.waitForFunction(() => window.__owReady, null, { timeout: 120000 });
  const loadMs = await page.evaluate(() => Math.round(window.__owReady));
  const m0 = await metrics(cdp);
  const load = {
    ready_ms: loadMs,
    task_ms: ms(m0.TaskDuration),
    script_ms: ms(m0.ScriptDuration),
    layout_ms: ms(m0.LayoutDuration),
    style_ms: ms(m0.RecalcStyleDuration),
    dom_nodes: m0.Nodes,
    js_heap_mb: +(m0.JSHeapUsedSize / 1048576).toFixed(1)
  };
  // Let the page settle (fonts, lazy pictures) before the next measurements.
  await page.waitForTimeout(1500);
  const notice = page.locator('.display-notice button').last();
  if (await notice.isVisible().catch(() => false)) await notice.click();

  // ---- scroll the whole service
  let scrollSel = '.show-scroll';
  if (layout === 'classic') {
    // Expand every item (the service manager's expand-all button, the last in its toolbar).
    await page.locator('.service-panel .deck-toolbar button').last().click();
    await page.waitForSelector('.service-panel .svc-children');
    scrollSel = '.service-panel .list';
  }
  await page.locator(scrollSel).evaluate((el) => (el.scrollTop = 0));
  await page.waitForTimeout(800);
  const s0 = await metrics(cdp);
  const sc = await page.evaluate(async (sel) => {
    const el = document.querySelector(sel);
    const frame = () => new Promise((r) => requestAnimationFrame(r));
    const times = [];
    let last = await frame();
    const t0 = performance.now();
    const height = el.scrollHeight;
    while (el.scrollTop + el.clientHeight < el.scrollHeight - 1) {
      el.scrollTop += 240;
      const now = await frame();
      times.push(now - last);
      last = now;
    }
    const total = performance.now() - t0;
    return {
      wall_ms: Math.round(total),
      frames: times.length,
      mean_frame_ms: +(times.reduce((a, b) => a + b, 0) / times.length).toFixed(1),
      max_frame_ms: Math.round(Math.max(...times)),
      frames_over_50ms: times.filter((x) => x > 50).length,
      scroll_height_px: height
    };
  }, scrollSel);
  const s1 = await metrics(cdp);
  const scroll = { ...sc, task_ms: ms(s1.TaskDuration - s0.TaskDuration) };

  // ---- Live steps
  await page.evaluate(() => document.activeElement?.blur());
  await page.waitForTimeout(500);
  const k0 = await metrics(cdp);
  const steps = 20;
  for (let i = 0; i < steps; i++) {
    await page.keyboard.press(i % 2 ? 'ArrowUp' : 'ArrowDown');
    await page.waitForTimeout(250);
  }
  const k1 = await metrics(cdp);
  const per = (k) => +(((k1[k] - k0[k]) * 1000) / steps).toFixed(1);
  const step = {
    steps,
    task_ms_per_step: per('TaskDuration'),
    script_ms_per_step: per('ScriptDuration'),
    layout_style_ms_per_step: +(per('LayoutDuration') + per('RecalcStyleDuration')).toFixed(1)
  };

  await ctx.close();
  return { load, scroll, step };
}

const median = (xs) => {
  const s = [...xs].sort((a, b) => a - b);
  return s[Math.floor(s.length / 2)];
};

const browser = await chromium.launch({ executablePath: CHROME, headless: true });
const all = {};
for (const variant of VARIANTS) {
  all[variant] = [];
  for (let i = 0; i < RUNS; i++) {
    await putSongLive();
    const r = await run(browser, variant);
    all[variant].push(r);
    console.log(variant, i + 1, JSON.stringify(r));
  }
}
await browser.close();

const rows = [
  ['load: ready (ms)', (r) => r.load.ready_ms],
  ['load: main thread (ms)', (r) => r.load.task_ms],
  ['load: script (ms)', (r) => r.load.script_ms],
  ['load: layout + style (ms)', (r) => r.load.layout_ms + r.load.style_ms],
  ['load: DOM nodes', (r) => r.load.dom_nodes],
  ['load: JS heap (MB)', (r) => r.load.js_heap_mb],
  ['scroll: wall time (ms)', (r) => r.scroll.wall_ms],
  ['scroll: frames', (r) => r.scroll.frames],
  ['scroll: mean frame (ms)', (r) => r.scroll.mean_frame_ms],
  ['scroll: worst frame (ms)', (r) => r.scroll.max_frame_ms],
  ['scroll: frames > 50 ms', (r) => r.scroll.frames_over_50ms],
  ['scroll: main thread (ms)', (r) => r.scroll.task_ms],
  ['Live step: main thread (ms/step)', (r) => r.step.task_ms_per_step],
  ['Live step: script (ms/step)', (r) => r.step.script_ms_per_step],
  ['Live step: layout + style (ms/step)', (r) => r.step.layout_style_ms_per_step]
];
const TITLES = { classic: 'Classic', show: 'Show', 'show-no-cv': 'Show, no content-visibility' };
let table = `| ${RATE}x CPU throttle, median of ${RUNS} | ${VARIANTS.map((v) => TITLES[v]).join(' | ')} |\n|---|${VARIANTS.map(() => '---').join('|')}|\n`;
for (const [name, f] of rows) table += `| ${name} | ${VARIANTS.map((v) => median(all[v].map(f))).join(' | ')} |\n`;
console.log(`\n${table}`);
writeFileSync(OUT, JSON.stringify({ rate: RATE, runs: RUNS, service: built, results: all, table }, null, 2));
console.log(`wrote ${OUT}`);
