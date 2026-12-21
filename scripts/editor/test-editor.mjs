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
//  5. No page errors on /display or /control.
// Everything the test adds is removed at the end.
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
  await post('/api/layers/mask', { mode: 'normal' }).catch(() => {});
  await browser.close();
}

console.log(failed ? `\n${failed} check(s) failed` : '\nall checks passed');
process.exit(failed ? 1 : 0);
