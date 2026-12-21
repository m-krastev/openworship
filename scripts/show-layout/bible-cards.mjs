// Bible slides on the console's slide cards, ALL CAPS for songs only, and the port setting.
// Run the server on a COPY of the church data, never on the live OpenLP folder.
//
//   node scripts/show-layout/bible-cards.mjs [base] [outdir]
//
// Checks: a Bible passage's cards use the Bible theme's text box and alignment and their text
// fits the card; ALL CAPS capitalises the song's cards and projector text but not the Bible's;
// Settings > Network access saves a port (and goes back to the default). Shots in outdir.
import { mkdirSync } from 'node:fs';

const BASE = process.argv[2] || 'http://127.0.0.1:4503';
const OUT = process.argv[3] || 'bible-cards-shots';
const PW = process.env.PW || '/private/tmp/claude-501/s/919150317624/scratchpad/pw/node_modules/playwright-core/index.mjs';
const CHROME = process.env.CHROME || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const { chromium } = await import(PW);
mkdirSync(OUT, { recursive: true });

let pass = 0;
let fail = 0;
function check(name, ok, detail = '') {
  if (ok) pass++;
  else fail++;
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${detail ? `  (${detail})` : ''}`);
}
async function api(url, opts = {}) {
  const r = await fetch(BASE + url, { headers: { 'Content-Type': 'application/json' }, ...opts });
  if (!r.ok) throw new Error(`${url}: ${r.status} ${await r.text()}`);
  return r.json();
}

// A service: a Bible passage, then a song.
await api('/api/service/clear', { method: 'POST' });
const bibles = await api('/api/bibles');
const ref = 'Битие 19:2-3, 6, 8-9, 11, 13-14, 16, 18-19, 21, 24';
const passage = await api(`/api/bibles/${encodeURIComponent(bibles[0].id)}/lookup?ref=${encodeURIComponent(ref)}`);
const songs = await api('/api/songs?q=&limit=50');
const song = await api(`/api/songs/${songs.find((s) => s.verse_order)?.id ?? songs[0].id}`);
await api('/api/service/add', { method: 'POST', body: JSON.stringify(passage) });
await api('/api/service/add', { method: 'POST', body: JSON.stringify(song) });
const saved = await api('/api/settings');
await api('/api/settings', { method: 'PUT', body: JSON.stringify({ ...saved, all_caps: true, language: 'bg' }) });
const st = await api('/api/state');
await api('/api/live', { method: 'POST', body: JSON.stringify({ item: st.service[0], slide_index: 6, service_index: 0 }) });

const browser = await chromium.launch({ executablePath: CHROME, headless: true });
const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
const errors = [];
page.on('pageerror', (e) => errors.push(e.message));
await page.addInitScript(() => localStorage.setItem('ow_console_layout', 'show'));
await page.goto(`${BASE}/control`);
await page.waitForSelector('.show-block[data-row="1"] .sg-card');
await page.waitForTimeout(800);

const bibleTheme = (await api('/api/state')).live_theme;
const cards = await page.evaluate(() => {
  const read = (row) =>
    [...document.querySelectorAll(`.show-block[data-row="${row}"] .sg-card`)].map((c) => {
      const box = c.querySelector('.sg-text');
      const lines = c.querySelector('.sg-lines');
      if (!box) return null;
      const cs = getComputedStyle(box);
      return {
        align: cs.textAlign,
        transform: getComputedStyle(lines).textTransform,
        fits: lines.scrollHeight <= box.clientHeight + 1,
        over: lines.scrollHeight - box.clientHeight,
        sup: lines.querySelectorAll('sup').length
      };
    });
  return { bible: read(0), song: read(1) };
});
const wantAlign = { 0: 'left', 1: 'right', 3: 'justify' }[bibleTheme?.horizontal_align] ?? 'center';
const bc = cards.bible.filter(Boolean);
check('Bible cards use the theme alignment', bc.length > 0 && bc.every((c) => c.align === wantAlign), `${bc[0]?.align} vs ${wantAlign}`);
check('Bible cards show verse numbers raised', bc.some((c) => c.sup > 0));
check('Bible card text fits the card', bc.every((c) => c.fits), bc.map((c) => c.over).join(','));
check('ALL CAPS leaves Bible cards alone', bc.every((c) => c.transform === 'none'));
const sc = cards.song.filter(Boolean);
check('ALL CAPS capitalises song cards', sc.length > 0 && sc.every((c) => c.transform === 'uppercase'));
const liveCaps = await page.evaluate(() => {
  const el = document.querySelector('.live-monitor [style*="font-size"], .show-right [style*="font-size"]');
  return el ? getComputedStyle(el).textTransform : null;
});
check('ALL CAPS leaves the live Bible slide alone', liveCaps === 'none', String(liveCaps));
await page.screenshot({ path: `${OUT}/show-bible-1280x800-bg.png` });
// The projector page itself.
const disp = await browser.newPage({ viewport: { width: 1280, height: 720 } });
await disp.goto(`${BASE}/display`);
await disp.waitForTimeout(1000);
await disp.screenshot({ path: `${OUT}/display-bible-1280x720.png` });
// Song live: capitals on the projector.
await api('/api/live', { method: 'POST', body: JSON.stringify({ item: st.service[1], slide_index: 0, service_index: 1 }) });
await disp.waitForTimeout(800);
const songCaps = await disp.evaluate(() => {
  const el = [...document.querySelectorAll('[style*="font-size"]')].find((e) => e.textContent.trim());
  return el ? getComputedStyle(el).textTransform : null;
});
check('ALL CAPS capitalises the live song on the projector', songCaps === 'uppercase', String(songCaps));
await disp.close();

// Settings > Network access: the port.
await page.evaluate(() => document.activeElement?.blur());
await page.keyboard.press('Control+,');
await page.waitForSelector('.dlg-nav');
await page.locator('.dlg-nav button', { hasText: /Достъп от мрежата|Network access/ }).first().click();
await page.waitForSelector('.port-form');
await page.locator('.port-form input').fill('8123');
await page.locator('.port-form button[type="submit"]').click();
await page.waitForTimeout(500);
const port = await api('/api/server/port');
check('Settings saves a port', port.saved === 8123, JSON.stringify(port));
await page.screenshot({ path: `${OUT}/settings-port-bg.png` });
await page.locator('.port-form input').fill('6000');
await page.locator('.port-form button[type="submit"]').click();
await page.waitForTimeout(400);
check('A port browsers refuse is refused', (await api('/api/server/port')).saved === 8123 && (await page.locator('.ow-banner.warn').count()) > 0);
await page.locator('.port-form button[type="button"]').click();
await page.waitForTimeout(400);
check('Back to the default port', (await api('/api/server/port')).saved == null);

check('no page errors', errors.length === 0, errors.join(' | '));
await browser.close();
console.log(`\n${pass} passed, ${fail} failed`);
process.exit(fail ? 1 : 0);
