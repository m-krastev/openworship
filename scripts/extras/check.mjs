// Headless browser check of the round-4 extras: footer alignment from the theme, song
// favourites, team notes on slides, and "Even out wrapped lines". NOT RUN YET (written without
// a build); expect to fix selectors on the first run.
//
//   node scripts/extras/check.mjs [base] [shots-dir]      (default http://127.0.0.1:4505)
//
// Needs a running server on a COPY of the church data, never the live OpenLP folder:
//   cp -R <OpenLP Data> /tmp/olpcopy
//   OPENWORSHIP_DISPLAY_BROWSER=/usr/bin/true ./target/release/openworship \
//     --data-dir /tmp/olpcopy --port 4505 --host 127.0.0.1 --no-open
// Playwright comes from PW (default: the scratchpad install); Chrome runs headless (CHROME).
// It changes the copy: stars one song and unstars it again, sets and removes one team note,
// switches balance_lines on and back, replaces Preview / Live.
import { mkdirSync } from 'node:fs';

const BASE = process.argv[2] || 'http://127.0.0.1:4505';
const SHOTS = process.argv[3] || 'extras-shots';
const PW = process.env.PW || '/private/tmp/claude-501/s/919150317624/scratchpad/pw/node_modules/playwright-core/index.mjs';
const CHROME = process.env.CHROME || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const { chromium } = await import(PW);
mkdirSync(SHOTS, { recursive: true });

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
const state = () => api('/api/state');
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
async function waitFor(pred, what, timeout = 5000) {
  const t0 = Date.now();
  while (Date.now() - t0 < timeout) {
    const v = await pred();
    if (v) return v;
    await sleep(80);
  }
  throw new Error(`timed out waiting for ${what}`);
}

const browser = await chromium.launch({ executablePath: CHROME, headless: true });
const context = await browser.newContext({ viewport: { width: 1440, height: 900 } });
await context.addInitScript(() => {
  localStorage.setItem('ow_console_layout', 'classic');
  localStorage.setItem('ow-songs-favourites-only', '0');
});
const pageErrors = [];
async function open(path) {
  const p = await context.newPage();
  p.on('pageerror', (e) => pageErrors.push(`${path}: ${e}`));
  p.on('console', (m) => m.type() === 'error' && pageErrors.push(`${path} console: ${m.text()}`));
  await p.goto(BASE + path);
  return p;
}

// A song with a chorus that repeats, for the notes.
const songs = await api('/api/songs?q=&limit=10000');
let song = null;
for (const s of songs.filter((x) => x.verse_order).slice(0, 80)) {
  const it = await api(`/api/songs/${s.id}`);
  const keys = it.slides.map((x) => x.openlp_key);
  if (keys.some((k, i) => k && keys.indexOf(k) !== i)) {
    song = it;
    break;
  }
}
song ??= await api(`/api/songs/${songs[0].id}`);
console.log(`song: ${song.title} (${song.source_id}), ${song.slides.length} slides`);
const settings0 = await api('/api/settings');

try {
  // ------------------------------------------------------------ 1. footer alignment
  {
    const themes = await api('/api/themes');
    const t = await api(`/api/themes/${encodeURIComponent(themes[0].name)}`);
    check('themes carry footer alignment', 'horizontal_align_footer' in t && 'vertical_align_footer' in t,
      `${t.name}: h=${t.horizontal_align_footer} v=${t.vertical_align_footer}`);
    await api('/api/live', { method: 'POST', body: JSON.stringify({ item: song, slide_index: 0 }) });
    await api('/api/layers/mask', { method: 'POST', body: JSON.stringify({ mode: 'normal' }) });
    const st = await state();
    const display = await open('/display');
    const footer = display.locator('.footer-box');
    if (await footer.count()) {
      const css = await footer.evaluate((el) => {
        const c = getComputedStyle(el);
        return { display: c.display, textAlign: c.textAlign, justify: c.justifyContent };
      });
      const want = ['left', 'right', 'center', 'justify'][st.live_theme?.horizontal_align_footer ?? 0];
      check('the footer is a flex column aligned as the theme says', css.display === 'flex' && css.textAlign === want, JSON.stringify(css));
    } else {
      console.log('SKIP  footer alignment on /display (the live theme hides the footer)');
    }
    await display.screenshot({ path: `${SHOTS}/1-display-footer.png` });
    await display.close();
  }

  // ------------------------------------------------------------ 2. favourites
  const console_ = await open('/control');
  await console_.waitForSelector('.compact-row');
  {
    const row = console_.locator('.compact-row').first();
    const title = (await row.getAttribute('title')) || '';
    await row.hover();
    await row.locator('.fav-star').click();
    await waitFor(async () => (await row.getAttribute('class')).includes('fav'), 'the star');
    const st = await state();
    check('a click on the star makes the song a favourite', st.favourite_songs.length >= 1, title);
    await console_.locator('.fav-filter').click();
    await sleep(150);
    const shown = await console_.locator('.compact-row:has(.fav-star)').count();
    check('the Favourites filter lists only favourites', shown === st.favourite_songs.length, `${shown} rows`);
    await console_.screenshot({ path: `${SHOTS}/2-favourites-filter.png` });
    // Context menu entry unstars it again.
    await console_.locator('.compact-row').first().click({ button: 'right' });
    await console_.locator('.ctx-menu button').nth(3).click(); // Preview, Live, Add to service, (Un)favourite
    await waitFor(async () => (await state()).favourite_songs.length === st.favourite_songs.length - 1, 'unstar');
    check('the context menu removes the favourite', true);
    await console_.locator('.fav-filter').click();
  }

  // ------------------------------------------------------------ 3. team notes
  {
    await api('/api/preview', { method: 'POST', body: JSON.stringify({ item: song, slide_index: 0 }) });
    const keys = song.slides.map((s) => s.openlp_key);
    const target = keys.findIndex((k, i) => k && keys.indexOf(k) !== i) >= 0 ? keys.indexOf(keys.find((k, i) => keys.indexOf(k) !== i)) : 0;
    const NOTE = 'Band repeats the chorus twice (test)';
    const rows = console_.locator('.slide-card:not(.live-slide-btn)');
    await rows.nth(target).click({ button: 'right' });
    await console_.locator('.ctx-menu button').last().click(); // "Note for the team…"
    await console_.locator('.ow-dialog input.input').fill(NOTE);
    await console_.keyboard.press('Enter');
    const st = await waitFor(async () => {
      const s = await state();
      return Object.values(s.team_notes?.preview ?? {}).includes(NOTE) && s;
    }, 'the note');
    const noted = Object.keys(st.team_notes.preview).map(Number);
    const sameKey = keys.map((k, i) => (k === keys[target] ? i : -1)).filter((i) => i >= 0);
    check('the note is on every slide of that verse', JSON.stringify(noted) === JSON.stringify(sameKey), `${noted} vs ${sameKey}`);
    check('the Preview list shows it', (await console_.locator('.slide-card .team-note').first().textContent())?.includes(NOTE));
    await console_.screenshot({ path: `${SHOTS}/3-note-console.png` });

    // Live: /stage shows it, /display and /obs never do.
    await api('/api/live', { method: 'POST', body: JSON.stringify({ item: song, slide_index: target }) });
    const stage = await open('/stage');
    await stage.waitForSelector('.current-box');
    await sleep(300);
    check('/stage shows the note under the current slide', ((await stage.locator('.current-box .team-note').textContent().catch(() => '')) || '').includes(NOTE));
    await stage.screenshot({ path: `${SHOTS}/3-note-stage.png` });
    for (const path of ['/display', '/obs']) {
      const p = await open(path);
      await sleep(600);
      const text = await p.evaluate(() => document.body.innerText);
      check(`${path} never shows the note`, !text.includes(NOTE));
      await p.close();
    }
    await stage.close();
    // Remove it again.
    await api('/api/slide-notes', { method: 'PUT', body: JSON.stringify({ where: 'live', slide_index: target, note: '' }) });
    check('an empty note removes it', !Object.values((await state()).team_notes.live).includes(NOTE));
  }

  // ------------------------------------------------------------ 4. even out wrapped lines
  {
    await api('/api/settings', { method: 'PUT', body: JSON.stringify({ ...settings0, balance_lines: true }) });
    const display = await open('/display');
    await display.waitForSelector('.main-text');
    await sleep(300);
    const info = await display.evaluate(() => {
      const line = document.querySelector('.main-text.balanced .ow-line');
      const c = line && getComputedStyle(line);
      return { lines: document.querySelectorAll('.main-text .ow-line').length, wrap: c ? c.textWrap || c.textWrapStyle : null, ua: navigator.userAgent };
    });
    check('balanced: one block per written line with text-wrap: balance', info.lines > 0 && /balance/.test(String(info.wrap)), JSON.stringify(info));
    await display.screenshot({ path: `${SHOTS}/4-display-balanced.png` });
    const preview = await console_.evaluate(() => document.querySelectorAll('.monitor-box .main-text.balanced').length);
    check('the console monitors match', preview >= 1, `${preview} balanced monitors`);
    await display.close();
    await api('/api/settings', { method: 'PUT', body: JSON.stringify({ ...settings0, balance_lines: false }) });
    const off = await open('/display');
    await sleep(400);
    check('off: the old rendering (no line blocks)', (await off.locator('.ow-line').count()) === 0);
    await off.close();
  }
  await console_.close();
} catch (e) {
  failed++;
  console.log(`FAIL  ${e.stack || e}`);
} finally {
  await api('/api/settings', { method: 'PUT', body: JSON.stringify(settings0) }).catch(() => {});
  await browser.close();
}

check('no page errors', pageErrors.length === 0, pageErrors.slice(0, 5).join(' | '));
console.log(failed ? `${failed} FAILED` : 'all passed');
process.exit(failed ? 1 : 0);
