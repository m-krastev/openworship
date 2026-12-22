// Headless browser test of overlays and slide layouts (src/overlays.rs, LayoutEditor,
// OverlayPanel, ItemLayer).
//
//   node scripts/editor/test-editor.mjs [base] [data-dir]
//        base      default http://127.0.0.1:4504
//        data-dir  the Data folder the server runs on (a COPY), for the songs.sqlite checks
//
// Needs a running server on a COPY of the church data, e.g.
//   OPENWORSHIP_DISPLAY_BROWSER=/usr/bin/true ./target/release/openworship \
//     --data-dir <copy> --port 4504 --host 127.0.0.1 --no-open
// Playwright comes from PW (default: the scratchpad install); Chrome runs headless.
//
// Checks:
//  1. An overlay with a countdown, switched on, shows on /display and counts down; it stays up
//     after Clear and under Theme, Black covers it; switched off it goes.
//  2. A slide item saved on one verse of a song shows on /display with that verse (also where
//     the verse comes again in the verse order) and not with the other verses.
//  3. OpenLP's song is unchanged: the lyrics XML, verse order and last_modified of the song in
//     songs.sqlite (read with node:sqlite), and songs.sqlite's bytes.
//  4. The console: the overlay panel shows the overlay as on and switches it off; the layout
//     editor opens from a Live slide's context menu with the saved item, an arrow key nudges
//     it, Save writes it.
//  5. Round 4 fixes: a ticker isn't rebuilt while it is resized in the editor, and run once it
//     ends readable inside its box; a countdown at zero leaves no timer running on /display;
//     the overlay ⋯ menu of the last overlay is whole on screen (Classic and Show), Escape and
//     scrolling close it and Escape doesn't reach the console's shortcuts; overlays paint over
//     the lyrics on /obs; the editor keeps the keyboard after an Add button and after a click
//     on its backdrop; Settings shows a missing audio output from the state snapshot.
//  6. No page errors on /display, /control or /obs.
// Everything the test adds is removed at the end. SHOTS=<folder> saves screenshots there.
import { createHash } from 'node:crypto';
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

const BASE = process.argv[2] || 'http://127.0.0.1:4504';
const DATA = process.argv[3] || process.env.DATA_DIR || '';
const PW = process.env.PW || '/private/tmp/claude-501/s/919150317624/scratchpad/pw/node_modules/playwright-core/index.mjs';
const CHROME = process.env.CHROME || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const { chromium } = await import(PW);

let failed = 0;
function check(name, ok, detail = '') {
  if (!ok) failed++;
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${detail ? `  (${detail})` : ''}`);
}

const api = async (url, opts = {}) => {
  const r = await fetch(BASE + url, { headers: { 'Content-Type': 'application/json' }, ...opts });
  if (!r.ok) throw new Error(`${url}: ${r.status} ${await r.text()}`);
  const ct = r.headers.get('content-type') || '';
  return ct.includes('json') ? r.json() : r.text();
};
const post = (url, body) => api(url, { method: 'POST', body: body === undefined ? undefined : JSON.stringify(body) });
const put = (url, body) => api(url, { method: 'PUT', body: JSON.stringify(body) });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const SHOTS = process.env.SHOTS || '';
const shot = async (page, name) => {
  if (SHOTS) await page.screenshot({ path: join(SHOTS, `${name}.png`) }).catch(() => {});
};
const extraOverlays = [];
async function putOverlay(id, body) {
  extraOverlays.push(id);
  return put(`/api/overlays/${id}`, body);
}

// --- songs.sqlite, read-only --------------------------------------------------------------
const songsDb = DATA ? join(DATA, 'songs', 'songs.sqlite') : '';
const fileHash = (p) => (p && existsSync(p) ? createHash('sha256').update(readFileSync(p)).digest('hex') : null);
let sqlite = null;
try {
  sqlite = await import('node:sqlite');
} catch {
  console.log('note: node:sqlite not available, comparing songs.sqlite bytes only');
}
function songRow(id) {
  if (!sqlite || !songsDb || !existsSync(songsDb)) return null;
  const db = new sqlite.DatabaseSync(songsDb, { readOnly: true });
  try {
    return db.prepare('SELECT lyrics, verse_order, last_modified FROM songs WHERE id = ?').get(id) ?? null;
  } finally {
    db.close();
  }
}

// --- A song with at least two different verses, ideally one that comes back in its order ---
const list = await api('/api/songs?q=&limit=300');
let song = null;
let keyA = null;
let keyB = null;
for (const s of list) {
  const it = await api(`/api/songs/${s.id}`);
  const keys = it.slides.map((sl) => (sl.openlp_key || '').toLowerCase());
  const distinct = [...new Set(keys.filter(Boolean))];
  if (distinct.length < 2) continue;
  const repeated = distinct.find((k) => keys.filter((x) => x === k).length > 1);
  if (!song || repeated) {
    song = it;
    keyA = repeated || distinct[0];
    keyB = distinct.find((k) => k !== keyA);
    if (repeated) break;
  }
}
if (!song) {
  console.log('FAIL  no song with two different verses in this data');
  process.exit(1);
}
const idxA = song.slides.findIndex((sl) => sl.openlp_key?.toLowerCase() === keyA);
const idxA2 = song.slides.findIndex((sl, i) => i > idxA && sl.openlp_key?.toLowerCase() === keyA);
const idxB = song.slides.findIndex((sl) => sl.openlp_key?.toLowerCase() === keyB);
console.log(`song ${song.source_id} "${song.title}": item on ${keyA} (slides ${idxA}${idxA2 >= 0 ? `, ${idxA2}` : ''}), other verse ${keyB} (slide ${idxB})`);

const rowBefore = songRow(song.source_id);
const hashBefore = fileHash(songsDb);
const ITEM_TEXT = `OW-ITEM-${Date.now().toString(36)}`;
const OVERLAY_ID = `owtest${Date.now().toString(36)}`;

const browser = await chromium.launch({ headless: true, executablePath: CHROME });
const pageErrors = [];
try {
  // ------------------------------------------------------------ slide item
  const saved = await put('/api/slide-items', {
    song_id: song.source_id,
    key: keyA,
    items: [{ id: 'owtest-item', type: 'text', x: 5, y: 5, w: 40, h: 10, text: ITEM_TEXT, style: { font_size: 5, background_opacity: 0.5 } }]
  });
  check('slide item saved', saved.items?.length === 1);
  const back = await api(`/api/slide-items?song_id=${song.source_id}`);
  check('slide item read back by verse key', back.items?.[keyA]?.[0]?.text === ITEM_TEXT);
  const index = await api('/api/slide-items/index');
  check('index lists the verse', (index.songs?.[String(song.source_id)] || []).includes(keyA));

  await post('/api/layers/mask', { mode: 'normal' });
  await post('/api/live', { item: song, slide_index: idxA, service_index: null });

  const display = await browser.newPage({ viewport: { width: 1280, height: 720 } });
  display.on('pageerror', (e) => pageErrors.push(`display: ${e.message}`));
  await display.goto(`${BASE}/display`);
  const itemOnDisplay = () => display.locator('.ow-items .ow-item', { hasText: ITEM_TEXT });
  await itemOnDisplay().first().waitFor({ state: 'visible', timeout: 6000 }).catch(() => {});
  check('slide item shows with its verse on /display', (await itemOnDisplay().count()) === 1);
  const box = await itemOnDisplay().first().boundingBox().catch(() => null);
  check('slide item is where it was put (top left)', box && box.x < 1280 * 0.2 && box.y < 720 * 0.2, JSON.stringify(box));

  await post(`/api/live/slide/${idxB}`);
  await sleep(600);
  check('slide item is gone on another verse', (await itemOnDisplay().count()) === 0);
  if (idxA2 >= 0) {
    await post(`/api/live/slide/${idxA2}`);
    await itemOnDisplay().first().waitFor({ state: 'visible', timeout: 4000 }).catch(() => {});
    check('slide item comes back where the verse repeats in the order', (await itemOnDisplay().count()) === 1);
  } else {
    console.log('skip  (this song repeats no verse)');
  }
  await post(`/api/live/slide/${idxA}`);
  await sleep(400);
  await post('/api/layers/clear/text');
  await sleep(500);
  check('Clear hides the slide item with the text', (await itemOnDisplay().count()) === 0);
  await post('/api/layers/mask', { mode: 'normal' });

  // ------------------------------------------------------------ overlay with a countdown
  await put(`/api/overlays/${OVERLAY_ID}`, {
    name: 'OW test countdown',
    obs: false,
    hide_when_done: false,
    items: [
      {
        id: 'cd',
        type: 'countdown',
        x: 30, y: 70, w: 40, h: 14,
        text: 'Начало след {time}',
        style: { font_size: 7, background_opacity: 0.6 },
        countdown: { mode: 'duration', duration: 125, format: 'mm:ss', at_zero: 'zero' }
      }
    ]
  });
  let st = await api('/api/state');
  check('overlay saved, not on yet', !st.overlays.active.some((o) => o.id === OVERLAY_ID));
  await post(`/api/overlays/${OVERLAY_ID}/active`, { on: true });
  st = await api('/api/state');
  check('overlay is on in the state', st.overlays.active.some((o) => o.id === OVERLAY_ID));

  const cdOnDisplay = () => display.locator('.ow-items .ow-item', { hasText: 'Начало след' });
  await cdOnDisplay().first().waitFor({ state: 'visible', timeout: 6000 }).catch(() => {});
  const t1 = (await cdOnDisplay().first().textContent().catch(() => '')) || '';
  check('countdown overlay shows on /display', /Начало след 0[12]:\d\d/.test(t1), t1);
  await sleep(2200);
  const t2 = (await cdOnDisplay().first().textContent().catch(() => '')) || '';
  check('countdown counts down', t2 && t2 !== t1, `${t1} -> ${t2}`);

  await post('/api/layers/clear/text');
  await sleep(500);
  check('overlay stays up after Clear', (await cdOnDisplay().count()) === 1);
  await post('/api/layers/mask', { mode: 'theme' });
  await sleep(500);
  check('overlay stays up under Theme', (await cdOnDisplay().count()) === 1);
  await post('/api/layers/mask', { mode: 'black' });
  await sleep(500);
  const covered = await display.evaluate(() => {
    const m = document.querySelector('.black-mask');
    return !!m && m.classList.contains('active') && getComputedStyle(m).opacity === '1';
  });
  check('Black covers the overlay', covered);
  await post('/api/layers/mask', { mode: 'normal' });

  // ------------------------------------------------------------ console
  const control = await browser.newPage({ viewport: { width: 1280, height: 800 } });
  control.on('pageerror', (e) => pageErrors.push(`control: ${e.message}`));
  await control.addInitScript(() => localStorage.setItem('ow_console_layout', 'classic'));
  await control.goto(`${BASE}/control`);
  const sw = control.locator(`.ov-row[data-overlay="${OVERLAY_ID}"] .ov-switch`);
  await sw.waitFor({ state: 'visible', timeout: 8000 }).catch(() => {});
  check('overlay panel lists the overlay as on', (await sw.getAttribute('aria-checked').catch(() => null)) === 'true');
  await sw.click().catch(() => {});
  await sleep(600);
  st = await api('/api/state');
  check('the panel switch takes it off', !st.overlays.active.some((o) => o.id === OVERLAY_ID));
  await cdOnDisplay().first().waitFor({ state: 'detached', timeout: 3000 }).catch(() => {});
  check('switched off: gone from /display', (await cdOnDisplay().count()) === 0);

  // The layout editor from a Live slide's context menu (Classic, list view).
  await post(`/api/live/slide/${idxA}`);
  await sleep(400);
  const liveRow = control.locator('.live-panel .live-slide-btn').nth(idxA);
  await liveRow.click({ button: 'right' }).catch(() => {});
  const menuItem = control.locator('.ctx-menu button', { hasText: /Edit layout|Оформление/ });
  await menuItem.click({ timeout: 3000 }).catch(() => {});
  const editor = control.locator('.le-window');
  await editor.waitFor({ state: 'visible', timeout: 4000 }).catch(() => {});
  check('layout editor opens from the Live slide menu', await editor.isVisible().catch(() => false));
  const hit = control.locator('.le-hit[data-item="owtest-item"]');
  await hit.waitFor({ state: 'visible', timeout: 4000 }).catch(() => {});
  check('editor shows the saved item', (await hit.count()) === 1);
  await hit.click().catch(() => {});
  await control.keyboard.press('ArrowRight');
  await control.keyboard.press('Shift+ArrowDown');
  await control.locator('.le-window [data-save]').click().catch(() => {});
  await editor.waitFor({ state: 'detached', timeout: 4000 }).catch(() => {});
  const moved = (await api(`/api/slide-items?song_id=${song.source_id}`)).items?.[keyA]?.[0];
  check('arrow keys nudged the item and Save wrote it', moved && moved.x === 5.5 && moved.y === 10, JSON.stringify(moved && { x: moved.x, y: moved.y }));
  const marks = await control.locator('.live-panel .live-slide-btn .layout-mark').count();
  check('Live slides with a layout carry a mark', marks >= 1, `${marks}`);

  // ------------------------------------------------------------ round 4 fixes
  await roundFourChecks(browser, pageErrors);

  // ------------------------------------------------------------ OpenLP's song unchanged
  const rowAfter = songRow(song.source_id);
  if (rowBefore) {
    check('song lyrics XML unchanged in songs.sqlite', rowAfter?.lyrics === rowBefore.lyrics);
    check('verse order and last_modified unchanged', rowAfter?.verse_order === rowBefore.verse_order && String(rowAfter?.last_modified) === String(rowBefore.last_modified));
    check('no OpenWorship text in the lyrics', !String(rowAfter?.lyrics).includes(ITEM_TEXT));
  } else {
    console.log('skip  lyrics comparison (give the data dir as the 2nd argument, Node 22.5+ for node:sqlite)');
  }
  if (hashBefore) check('songs.sqlite bytes unchanged', fileHash(songsDb) === hashBefore);
  if (DATA) check('slide items are in openworship_slide_items.json', readFileSync(join(DATA, 'openworship_slide_items.json'), 'utf8').includes(ITEM_TEXT));
  const edit = await api(`/api/songs/${song.source_id}/edit`);
  check('the song as OpenWorship reads it has no item text', !JSON.stringify(edit).includes(ITEM_TEXT));

  check('no page errors', pageErrors.length === 0, pageErrors.join(' | '));
} finally {
  // Clean up what the test added.
  await put('/api/slide-items', { song_id: song.source_id, key: keyA, items: [] }).catch(() => {});
  await api(`/api/overlays/${OVERLAY_ID}`, { method: 'DELETE' }).catch(() => {});
  for (const id of extraOverlays) await api(`/api/overlays/${id}`, { method: 'DELETE' }).catch(() => {});
  await post('/api/layers/mask', { mode: 'normal' }).catch(() => {});
  await browser.close();
}

console.log(failed ? `\n${failed} check(s) failed` : '\nall checks passed');
process.exit(failed ? 1 : 0);

async function roundFourChecks(browser, pageErrors) {
  const P = OVERLAY_ID;
  await post('/api/layers/mask', { mode: 'normal' });

  // --- A countdown at zero stops the display's timer --------------------------------------
  // Every setTimeout / setInterval / requestAnimationFrame the page asks for is counted, with
  // the stack where the dev server gives one (it names ItemLayer.svelte there).
  const disp = await browser.newPage({ viewport: { width: 1280, height: 720 } });
  disp.on('pageerror', (e) => pageErrors.push(`display2: ${e.message}`));
  await disp.addInitScript(() => {
    const log = (window.__owTimers = []);
    for (const name of ['setTimeout', 'setInterval', 'requestAnimationFrame']) {
      const orig = window[name];
      window[name] = function (...a) {
        log.push({ name, at: performance.now(), stack: new Error().stack || '' });
        return orig.apply(this, a);
      };
    }
  });
  await disp.goto(`${BASE}/display`);
  await sleep(1500);
  await putOverlay(`${P}z`, {
    name: 'OW test zero',
    items: [{ id: 'z', type: 'countdown', x: 30, y: 40, w: 40, h: 14, text: 'Нула {time}', style: { font_size: 7 }, countdown: { mode: 'duration', duration: 2, format: 'mm:ss', at_zero: 'zero' } }]
  });
  await post(`/api/overlays/${P}z/active`, { on: true });
  const zeroItem = disp.locator('.ow-items .ow-item', { hasText: 'Нула' });
  await zeroItem.first().waitFor({ state: 'visible', timeout: 6000 }).catch(() => {});
  const count = () => disp.evaluate(() => {
    const all = window.__owTimers;
    const named = all.some((x) => x.stack.includes('.svelte'));
    return { all: all.length, layer: all.filter((x) => x.stack.includes('ItemLayer')).length, named };
  });
  const c0 = await count();
  await sleep(1200);
  const c1 = await count();
  await disp.waitForFunction(() => /00:00/.test(document.body.innerText), null, { timeout: 6000 }).catch(() => {});
  await sleep(300);
  const c2 = await count();
  await sleep(4000);
  const c3 = await count();
  const zText = (await zeroItem.first().textContent().catch(() => '')) || '';
  check('countdown reaches 00:00 on /display', /Нула 00:00/.test(zText), zText);
  if (c0.named) {
    check('the countdown layer ticks while it runs', c1.layer > c0.layer, `${c0.layer} -> ${c1.layer}`);
    check('at zero the countdown layer asks for no more timers', c3.layer === c2.layer, `${c2.layer} -> ${c3.layer} in 4 s`);
  }
  check('at zero the display page asks for no timers at all', c3.all === c2.all, `${c2.all} -> ${c3.all} in 4 s${c0.named ? '' : ' (production build: no stacks)'}`);
  await post(`/api/overlays/${P}z/active`, { on: false });

  // --- A ticker run once ends readable inside its box (padding included) ------------------
  await putOverlay(`${P}t1`, {
    name: 'OW test ticker once',
    items: [{ id: 't1', type: 'ticker', x: 10, y: 80, w: 50, h: 10, text: 'OW-END', style: { font_size: 4, padding: 2, background_opacity: 0.6 }, ticker: { speed: 50, loop: false } }]
  });
  await post(`/api/overlays/${P}t1/active`, { on: true });
  const tick1 = disp.locator('.ow-ticker', { hasText: 'OW-END' });
  await tick1.first().waitFor({ state: 'visible', timeout: 6000 }).catch(() => {});
  await sleep(2500);
  const endBox = await disp.evaluate(() => {
    const box = [...document.querySelectorAll('.ow-ticker')].find((e) => e.textContent.includes('OW-END'));
    const text = box?.querySelector('.ow-ticker-text');
    if (!box || !text) return null;
    const b = box.getBoundingClientRect();
    const t = text.getBoundingClientRect();
    return { boxL: b.left, boxR: b.right, textL: t.left, textR: t.right };
  });
  check(
    'a ticker run once stops fully visible inside its box',
    endBox && endBox.textL >= endBox.boxL - 0.5 && endBox.textR <= endBox.boxR + 0.5 && endBox.textR > endBox.textL,
    JSON.stringify(endBox)
  );
  await shot(disp, 'display-ticker-once-end');
  await post(`/api/overlays/${P}t1/active`, { on: false });
  await disp.close();

  // --- Overlays above the lyrics on /obs ---------------------------------------------------
  await putOverlay(`${P}obs`, {
    name: 'OW test obs',
    obs: true,
    items: [{ id: 'ob', type: 'text', x: 0, y: 55, w: 100, h: 45, text: 'OW-OBS-OVERLAY', style: { font_size: 5, background: '#b91c1c', background_opacity: 1 } }]
  });
  await post(`/api/overlays/${P}obs/active`, { on: true });
  await post(`/api/live/slide/${idxA}`);
  const obs = await browser.newPage({ viewport: { width: 1280, height: 720 } });
  obs.on('pageerror', (e) => pageErrors.push(`obs: ${e.message}`));
  await obs.goto(`${BASE}/obs`);
  await obs.locator('.ow-obs-text').first().waitFor({ state: 'visible', timeout: 6000 }).catch(() => {});
  await obs.locator('.ow-obs-overlays .ow-item').first().waitFor({ state: 'visible', timeout: 6000 }).catch(() => {});
  await shot(obs, 'obs-overlay-over-lyrics');
  // Both layers ignore the pointer; for the paint-order question they are made hittable.
  await obs.addStyleTag({ content: '.ow-obs, .ow-obs *, .ow-obs-overlays, .ow-obs-overlays * { pointer-events: auto !important; }' });
  const topAtLyrics = await obs.evaluate(() => {
    const t = document.querySelector('.ow-obs-text');
    if (!t) return 'no lyrics';
    const r = t.getBoundingClientRect();
    const el = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
    return el?.closest('.ow-obs-overlays') ? 'overlay' : el?.closest('.ow-obs') ? 'lyrics' : String(el?.className);
  });
  check('on /obs an overlay paints over the lyrics, as on the projector', topAtLyrics === 'overlay', topAtLyrics);
  await obs.close();
  await post(`/api/overlays/${P}obs/active`, { on: false });

  // --- The console: ⋯ menu, editor focus, ticker resize, Settings -------------------------
  // Enough overlays that the panel's list scrolls.
  for (let i = 0; i < 9; i++) await putOverlay(`${P}m${i}`, { name: `OW test menu ${i + 1}`, items: [] });
  await putOverlay(`${P}tk`, {
    name: 'OW test ticker',
    items: [{ id: 'tk', type: 'ticker', x: 0, y: 80, w: 50, h: 10, text: 'OW-TICKER moving along the bottom', style: { font_size: 4 }, ticker: { speed: 8, loop: true } }]
  });

  async function menuCheck(layout) {
    const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
    page.on('pageerror', (e) => pageErrors.push(`control-${layout}: ${e.message}`));
    await page.addInitScript((l) => localStorage.setItem('ow_console_layout', l), layout);
    await page.goto(`${BASE}/control`);
    const rows = page.locator('.ov-panel .ov-row');
    await rows.first().waitFor({ state: 'visible', timeout: 8000 }).catch(() => {});
    await sleep(500);
    const last = rows.last();
    await last.scrollIntoViewIfNeeded().catch(() => {});
    await last.locator('.ov-more-btn').click().catch(() => {});
    const menu = page.locator('.ov-menu');
    await menu.waitFor({ state: 'visible', timeout: 3000 }).catch(() => {});
    const fit = await page.evaluate(() => {
      const m = document.querySelector('.ov-menu');
      if (!m) return null;
      const r = m.getBoundingClientRect();
      const buttons = [...m.querySelectorAll('button')];
      // Each entry is the topmost thing at its centre: not clipped, not covered.
      const reachable = buttons.every((b) => {
        const br = b.getBoundingClientRect();
        return b.contains(document.elementFromPoint(br.left + br.width / 2, br.top + br.height / 2));
      });
      return { top: r.top, bottom: r.bottom, left: r.left, right: r.right, vw: innerWidth, vh: innerHeight, n: buttons.length, reachable };
    });
    check(
      `${layout}: the last overlay's ⋯ menu is whole on screen`,
      fit && fit.n === 3 && fit.reachable && fit.top >= 0 && fit.left >= 0 && fit.bottom <= fit.vh && fit.right <= fit.vw,
      JSON.stringify(fit)
    );
    await shot(page, `control-${layout}-overlay-menu`);
    const maskBefore = (await api('/api/state')).layers?.mask;
    await page.keyboard.press('Escape');
    await sleep(300);
    const maskAfter = (await api('/api/state')).layers?.mask;
    check(`${layout}: Escape closes the menu and nothing else`, (await menu.count()) === 0 && maskAfter === maskBefore, `${maskBefore} -> ${maskAfter}`);
    await last.locator('.ov-more-btn').click().catch(() => {});
    await menu.waitFor({ state: 'visible', timeout: 3000 }).catch(() => {});
    await page.evaluate(() => {
      const list = document.querySelector('.ov-panel .ov-list');
      list?.scrollBy(0, -40);
      list?.dispatchEvent(new Event('scroll'));
    });
    await sleep(200);
    check(`${layout}: scrolling closes the menu`, (await menu.count()) === 0);
    return page;
  }
  (await menuCheck('show')).close();
  const control = await menuCheck('classic');
  control.on('dialog', (d) => d.accept());

  // The editor: an Add button doesn't keep the keyboard; a click on the backdrop doesn't lose it.
  await control.locator('.ov-panel [data-new-overlay]').click().catch(() => {});
  await control.locator('.ov-menu [data-template="blank"]').click().catch(() => {});
  const editor = control.locator('.le-window');
  await editor.waitFor({ state: 'visible', timeout: 4000 }).catch(() => {});
  await control.locator('.le-tool[data-add="text"]').click().catch(() => {});
  const hits = control.locator('.le-hit');
  const focusOnWindow = await control.evaluate(() => document.activeElement?.classList.contains('le-window'));
  await control.keyboard.press('Space');
  await control.keyboard.press('Enter');
  await sleep(200);
  check('after Add, focus is back on the editor and Space / Enter add nothing', focusOnWindow && (await hits.count()) === 1, `focus on window: ${focusOnWindow}, items: ${await hits.count()}`);
  const leftOf = () => hits.first().evaluate((e) => parseFloat(e.style.left));
  const x0 = await leftOf();
  await control.mouse.click(4, 4);
  await control.keyboard.press('ArrowRight');
  await sleep(150);
  const x1 = await leftOf();
  check('after a click on the backdrop, arrow keys still move the item', Math.abs(x1 - x0 - 0.5) < 0.01, `${x0} -> ${x1}`);
  await control.locator('.le-tool.danger').click().catch(() => {});
  await control.keyboard.press(process.platform === 'darwin' ? 'Meta+z' : 'Control+z');
  await sleep(150);
  check('after the toolbar Delete, Ctrl/Cmd+Z still works (the editor kept the keyboard)', (await hits.count()) === 1, `items: ${await hits.count()}`);
  await shot(control, 'editor-after-backdrop-click');
  await control.locator('.ow-dialog-close').click().catch(() => {});
  await editor.waitFor({ state: 'detached', timeout: 3000 }).catch(() => {});

  // A ticker resized in the editor keeps its node (no restart every frame).
  await control.locator(`.ov-row[data-overlay="${P}tk"] .ov-name`).dblclick().catch(() => {});
  await editor.waitFor({ state: 'visible', timeout: 4000 }).catch(() => {});
  const tkText = control.locator('.le-canvas .ow-ticker-text');
  await tkText.first().waitFor({ state: 'attached', timeout: 4000 }).catch(() => {});
  await sleep(300);
  const before = await control.evaluate(() => {
    const el = document.querySelector('.le-canvas .ow-ticker-text');
    if (!el) return null;
    el.__owMark = 1;
    window.__owTickerAdds = 0;
    new MutationObserver((ms) => {
      for (const m of ms) for (const n of m.addedNodes) if (n.nodeType === 1 && (n.matches('.ow-ticker-text') || n.querySelector?.('.ow-ticker-text'))) window.__owTickerAdds++;
    }).observe(document.querySelector('.le-canvas'), { childList: true, subtree: true });
    return { duration: getComputedStyle(el).animationDuration };
  });
  await control.locator('.le-hit[data-item="tk"]').click().catch(() => {});
  const handle = control.locator('.le-hit[data-item="tk"] .le-handle.h-e');
  const hb = await handle.boundingBox().catch(() => null);
  if (hb) {
    await control.mouse.move(hb.x + hb.width / 2, hb.y + hb.height / 2);
    await control.mouse.down();
    for (let i = 1; i <= 12; i++) await control.mouse.move(hb.x + hb.width / 2 + i * 15, hb.y + hb.height / 2);
    await control.mouse.up();
  }
  await sleep(200);
  const after = await control.evaluate(() => {
    const el = document.querySelector('.le-canvas .ow-ticker-text');
    return el ? { same: el.__owMark === 1, adds: window.__owTickerAdds, duration: getComputedStyle(el).animationDuration, running: el.getAnimations().length } : null;
  });
  check(
    'a ticker resized in the editor is not rebuilt (same node, its run just gets longer)',
    !!hb && before && after?.same && after.adds === 0 && after.duration !== before.duration && after.running === 1,
    JSON.stringify({ before, after })
  );
  await shot(control, 'editor-ticker-resized');
  await control.locator('.ow-dialog-close').click().catch(() => {});
  await editor.waitFor({ state: 'detached', timeout: 3000 }).catch(() => {});
  await control.close();

  // Settings: a chosen audio output that is unplugged, from the state snapshot.
  const sp = await browser.newPage({ viewport: { width: 1280, height: 800 } });
  sp.on('pageerror', (e) => pageErrors.push(`settings: ${e.message}`));
  await sp.addInitScript(() => {
    localStorage.setItem('ow_console_layout', 'classic');
    const d = Object.getOwnPropertyDescriptor(WebSocket.prototype, 'onmessage');
    Object.defineProperty(WebSocket.prototype, 'onmessage', {
      configurable: true,
      get() {
        return d.get.call(this);
      },
      set(fn) {
        d.set.call(this, (ev) => {
          try {
            const data = JSON.parse(ev.data);
            if (data?.mpv) {
              data.mpv.audio_device_missing = 'OW Test Speakers';
              return fn.call(this, { data: JSON.stringify(data) });
            }
          } catch {}
          return fn.call(this, ev);
        });
      }
    });
  });
  await sp.goto(`${BASE}/control`);
  await sleep(1500);
  await sp.locator('.menu-trigger').filter({ hasText: /Settings|Tools|Настройки/ }).last().click().catch(() => {});
  await sleep(300);
  await sp.locator('button', { hasText: /Configure OpenWorship|Настрой/ }).first().click().catch(() => {});
  const miss = sp.locator('[data-audio-missing]');
  await miss.waitFor({ state: 'visible', timeout: 4000 }).catch(() => {});
  const missText = (await miss.textContent().catch(() => '')) || '';
  check('Settings shows the missing audio output from the state', missText.includes('OW Test Speakers'), missText);
  await sp.close();
}
