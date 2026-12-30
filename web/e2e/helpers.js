// Shared setup for the end-to-end tests: the language/size option of each project, a small
// client for the server's API, and a reset before every test (empty service, nothing live,
// the starting settings) so the tests don't depend on each other's order.
import { test as base, expect } from '@playwright/test';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { tr } from '../src/lib/i18n.js';

const here = path.dirname(fileURLToPath(import.meta.url));
export const EVIDENCE = process.env.OW_E2E_EVIDENCE || '';

/** The server's data folder (a temp copy built by e2e/server.mjs). */
export function dataDir() {
  return fs.readFileSync(path.join(here, '.data-dir'), 'utf8').trim();
}

/** What the next File > Open "chooses": the tests never open the system's file dialog. */
export function pickFile(file) {
  fs.writeFileSync(path.join(dataDir(), '..', 'pick.txt'), file ? `${file}\n` : '');
}

/** What "GitHub" (e2e/server.mjs) says the latest release is: a release, `{ status, body }` for
 * trouble, or null for 404. OpenWorship forgets that it asked today. */
export function githubRelease(release) {
  const dir = path.join(dataDir(), '..');
  for (const f of ['release.json', 'release-requests.jsonl', 'app/updates.json']) fs.rmSync(path.join(dir, f), { force: true });
  if (release) fs.writeFileSync(path.join(dir, 'release.json'), JSON.stringify(release.status ? release : { status: 200, body: JSON.stringify(release) }));
}

/** The requests "GitHub" got since then. */
export function githubRequests() {
  const file = path.join(dataDir(), '..', 'release-requests.jsonl');
  return fs.existsSync(file) ? fs.readFileSync(file, 'utf8').trim().split('\n').map((l) => JSON.parse(l)) : [];
}

export function makeApi(request) {
  const call = async (method, url, body) => {
    const r = await request.fetch(url, {
      method,
      headers: { 'Content-Type': 'application/json' },
      data: body === undefined ? undefined : JSON.stringify(body)
    });
    if (!r.ok()) throw new Error(`${method} ${url}: ${r.status()} ${await r.text()}`);
    const ct = r.headers()['content-type'] || '';
    return ct.includes('json') ? r.json() : r.text();
  };
  const api = {
    get: (u) => call('GET', u),
    post: (u, b = {}) => call('POST', u, b),
    put: (u, b) => call('PUT', u, b),
    del: (u) => call('DELETE', u),
    state: () => call('GET', '/api/state'),
    settings: () => call('GET', '/api/settings'),
    patchSettings: (patch) => call('PATCH', '/api/settings', patch),
    song: (id) => call('GET', `/api/songs/${id}`),
    async songByTitle(title) {
      const list = await call('GET', `/api/songs?q=&limit=500`);
      const s = list.find((x) => x.title === title);
      if (!s) throw new Error(`no song "${title}"`);
      return api.song(s.id);
    },
    async addSongs(...titles) {
      for (const t of titles) await api.post('/api/service/add', await api.songByTitle(t));
      return api.state();
    },
    goLive: (row, slide = 0) => api.post(`/api/service/${row}/select`, { live: true }).then(() => slide ? api.post(`/api/live/slide/${slide}`) : null),
    mask: (mode) => api.post('/api/layers/mask', { mode }),
    /** Wait until /api/state satisfies `pred`. */
    async waitState(pred, what = 'state', timeout = 5000) {
      const t0 = Date.now();
      let st;
      while (Date.now() - t0 < timeout) {
        st = await api.state();
        if (pred(st)) return st;
        await new Promise((r) => setTimeout(r, 60));
      }
      throw new Error(`timed out waiting for ${what}`);
    }
  };
  return api;
}

// The settings the server started with, read once per server run and kept on disk: Playwright
// starts a new worker (and reloads this module) after every failed test.
const BASELINE = path.join(here, '.baseline.json');
async function baselineSettings(api) {
  if (fs.existsSync(BASELINE)) return JSON.parse(fs.readFileSync(BASELINE, 'utf8'));
  const s = await api.settings();
  fs.writeFileSync(BASELINE, JSON.stringify(s));
  return s;
}

export const test = base.extend({
  lang: ['en', { option: true }],
  /** Console layout for this test: 'classic' (the default) or 'show'. */
  layout: ['classic', { option: true }],
  api: async ({ request }, use) => {
    await use(makeApi(request));
  },
  /** The UI text for a key in this project's language. */
  t: async ({ lang }, use) => {
    await use((key) => tr(lang, key));
  },
  _reset: [
    async ({ api, lang, page, layout }, use) => {
      await api.put('/api/settings', { ...(await baselineSettings(api)), language: lang });
      await api.post('/api/service/clear');
      await api.post('/api/layers/clear/all');
      await api.mask('normal');
      await api.post('/api/overlays/all-off').catch(() => {});
      await page.addInitScript((l) => {
        if (!sessionStorage.getItem('ow_e2e_init')) {
          sessionStorage.setItem('ow_e2e_init', '1');
          localStorage.clear();
          localStorage.setItem('ow_console_layout', l);
        }
      }, layout);
      const errors = [];
      page.on('pageerror', (e) => errors.push(String(e)));
      await use();
      expect(errors, 'no uncaught errors in the page').toEqual([]);
    },
    { auto: true }
  ]
});

export { expect };

/** Open the console and wait for it to be ready. */
export async function openConsole(page, lang) {
  await page.goto('/control');
  await page.waitForSelector('.menubar .menu-trigger');
  await expect(page.locator('.menubar .menu-trigger').first()).toHaveText(tr(lang, 'menu_file'));
  await expect(page.locator('.menubar[data-connected="true"]')).toHaveCount(1);
}

/**
 * Text or controls cut off inside `root` (a selector): elements whose content is wider or taller
 * than their box while they hide the overflow or are a button/label, plus anything poking out of
 * a dialog's box. Returns readable descriptions; [] means nothing is cut off.
 */
export async function clippedIn(page, root = 'body', { tall = true } = {}) {
  // Toolbars fit themselves to their width a frame after a change (fitToolbar).
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
  return page.evaluate(
    ([rootSel, tall]) => {
      const bad = [];
      const roots = [...document.querySelectorAll(rootSel)];
      const name = (el) => {
        const cls = [...el.classList].filter((c) => !c.startsWith('svelte-')).join('.');
        const txt = (el.getAttribute('aria-label') || el.title || el.textContent || '').trim().replace(/\s+/g, ' ').slice(0, 50);
        return `${el.tagName.toLowerCase()}${cls ? '.' + cls : ''} "${txt}"`;
      };
      const visible = (el) => {
        if (!el.getClientRects().length) return false;
        const cs = getComputedStyle(el);
        return cs.visibility !== 'hidden' && cs.display !== 'none' && Number(cs.opacity) !== 0;
      };
      for (const r of roots) {
        const items = r.querySelectorAll('button, label, .btn, .tab, [role="tab"], h1, h2, h3, h4, .menu-trigger, .dropdown > button, legend, th, .chip, .pill, .tag, .badge');
        for (const el of items) {
          if (!visible(el)) continue;
          const cs = getComputedStyle(el);
          // Text meant to be cut with an ellipsis says so; it carries the full text in a title.
          if (cs.textOverflow === 'ellipsis' && el.title) continue;
          const clips = cs.overflowX !== 'visible' || el.tagName === 'BUTTON';
          if (clips && el.scrollWidth > el.clientWidth + 1 && el.clientWidth > 0) bad.push(`${name(el)}: ${el.scrollWidth}px of text in ${el.clientWidth}px`);
          if (tall && clips && cs.overflowY !== 'visible' && el.scrollHeight > el.clientHeight + 2 && el.clientHeight > 0 && !['auto', 'scroll'].includes(cs.overflowY)) bad.push(`${name(el)}: ${el.scrollHeight}px tall in ${el.clientHeight}px`);
          // Wider than the box that clips it sideways (a list or panel with overflow hidden).
          const r = el.getBoundingClientRect();
          for (let p = el.parentElement; p && p !== document.body; p = p.parentElement) {
            const pcs = getComputedStyle(p);
            if (pcs.overflowX === 'visible') continue;
            if (pcs.overflowX === 'auto' || pcs.overflowX === 'scroll') break;
            const pr = p.getBoundingClientRect();
            if (r.width && (r.right > pr.right + 1 || r.left < pr.left - 1) && !(cs.textOverflow === 'ellipsis' && el.title)) {
              bad.push(`${name(el)}: runs ${Math.round(Math.max(r.right - pr.right, pr.left - r.left))}px past ${[...p.classList].filter((c) => !c.startsWith('svelte-')).join('.') || p.tagName}`);
            }
            break;
          }
        }
        // A select's chosen option wider than the select (Chrome cuts it without an ellipsis).
        const ctx = document.createElement('canvas').getContext('2d');
        for (const s of r.querySelectorAll('select')) {
          if (!visible(s) || !s.selectedOptions[0]) continue;
          const cs = getComputedStyle(s);
          ctx.font = `${cs.fontWeight} ${cs.fontSize} ${cs.fontFamily}`;
          const text = ctx.measureText(s.selectedOptions[0].textContent.trim()).width;
          // Chrome draws its arrow (~20px) inside the box, besides the padding.
          const room = s.clientWidth - parseFloat(cs.paddingLeft) - parseFloat(cs.paddingRight) - (cs.appearance === 'none' ? 0 : 20);
          if (text > room + 1) bad.push(`${name(s)} "${s.selectedOptions[0].textContent.trim()}": ${Math.round(text)}px of text in ${Math.round(room)}px`);
        }
        // Dialogs and their buttons stay inside the window.
        const box = r.getBoundingClientRect();
        if (r !== document.body && (box.right > innerWidth + 1 || box.bottom > innerHeight + 1 || box.left < -1 || box.top < -1)) bad.push(`${name(r)} runs outside the window`);
      }
      return [...new Set(bad)];
    },
    [root, tall]
  );
}

/** A song's right-click menu: `action` as in ContextMenu.svelte ('edit_song', 'delete_song'). */
export async function songMenu(page, row, word) {
  await row.click({ button: 'right' });
  await page.locator('.ctx-menu').getByRole('menuitem', { name: word }).first().click();
}

/** Save a screenshot under the evidence folder (only when OW_E2E_EVIDENCE is set). */
export async function evidence(page, testInfo, name, opts = {}) {
  if (!EVIDENCE) return;
  const file = path.join(EVIDENCE, `${testInfo.project.name}-${name}.png`);
  fs.mkdirSync(path.dirname(file), { recursive: true });
  await page.screenshot({ path: file, ...opts });
}

/** Answer the open question (lib/ask.js) with its "yes" or its other button. */
export async function answer(page, yes = true) {
  const box = page.locator('.ow-ask');
  await expect(box).toBeVisible();
  expect(await clippedIn(page, '.ow-ask')).toEqual([]);
  await box.locator(`[data-answer="${yes ? 'yes' : 'no'}"]`).click();
  await expect(box).toHaveCount(0);
}

/** Choose a console layout from View > Layout. */
export async function chooseLayout(page, which) {
  await page.locator('.menu-left .menu-item').nth(1).locator('.menu-trigger').click();
  await page.locator(`.dropdown .layout-${which}`).click();
  await page.waitForSelector(which === 'show' ? '.show-workspace' : '.workspace');
}

/** Open a top menu by its position (0 File, 1 View, 2 Tools, 3 Settings, 4 Help). */
export async function openMenu(page, n) {
  await page.locator('.menu-left .menu-item').nth(n).locator('.menu-trigger').click();
  return page.locator('.menu-left .menu-item').nth(n).locator('.dropdown').first();
}

/** What `clippedIn` leaves out: hints in empty fields, and buttons whose text takes a line too many. */
export const alsoCut = (page, root) =>
  page.evaluate((rootSel) => {
    const bad = new Set();
    const ctx = document.createElement('canvas').getContext('2d');
    for (const r of document.querySelectorAll(rootSel)) {
      for (const el of r.querySelectorAll('input[placeholder]')) {
        const cs = getComputedStyle(el);
        ctx.font = `${cs.fontWeight} ${cs.fontSize} ${cs.fontFamily}`;
        const over = ctx.measureText(el.placeholder).width - (el.clientWidth - parseFloat(cs.paddingLeft) - parseFloat(cs.paddingRight));
        if (el.clientWidth && over > 1) bad.add(`hint "${el.placeholder}": ${Math.round(over)}px too long`);
      }
      for (const el of r.querySelectorAll('button')) {
        if (el.clientHeight && el.scrollHeight > el.clientHeight + 2) bad.add(`button "${el.textContent.trim()}": too tall`);
      }
      // Shortened with "…" and a tooltip: fine for a song's title, not for the tabs themselves.
      for (const el of r.querySelectorAll('.media-kinds *')) {
        if (!el.children.length && el.scrollWidth > el.clientWidth && getComputedStyle(el).textOverflow === 'ellipsis') bad.add(`"${el.textContent.trim()}": shortened`);
      }
    }
    return [...bad];
  }, root);
