// Headless browser test of the console's Show layout and section jump bar.
//
//   node scripts/show-layout/test-ui.mjs [base]        (default http://127.0.0.1:4503)
//
// Needs a running server on a COPY of the church data, e.g.
//   OPENWORSHIP_DISPLAY_BROWSER=/usr/bin/true ./target/release/openworship \
//     --data-dir <copy> --port 4503 --host 127.0.0.1 --no-open
// Playwright comes from PW (default: the scratchpad install); Chrome runs headless.
// It replaces the server's service with ~25 real songs (build-service.mjs).
//
// Checks: switching layouts from the View menu; a click on a slide in the Show grid makes that
// item and slide live (read back from /api/state); the grid follows the live slide; keyboard
// stepping; the jump bar jumps and lights the live section (Show and Classic); Show / Black /
// Theme / Clear are on screen and work; the library and the service list share the left column
// (a bar between them to drag, remembered); a pick in the library opens the preview area under
// the slides, which sends live, adds to the service and closes with Escape or its button; keys
// typed in the library search stay there; the choice survives a reload; nothing is cut off at
// 1280x800 in English and Bulgarian; the jump bar stays one row on a narrow screen; no page errors.
import { buildService } from './build-service.mjs';
import { sectionButtons } from '../../web/src/lib/showLayout.js';
import { tr } from '../../web/src/lib/i18n.js';

const BASE = process.argv[2] || 'http://127.0.0.1:4503';
const PW = process.env.PW || '/private/tmp/claude-501/s/919150317624/scratchpad/pw/node_modules/playwright-core/index.mjs';
const CHROME = process.env.CHROME || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const { chromium } = await import(PW);

const results = [];
let failed = 0;
function check(name, ok, detail = '') {
  results.push({ name, ok: !!ok, detail });
  if (!ok) failed++;
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${detail ? `  (${detail})` : ''}`);
}

const api = async (url, opts = {}) => {
  const r = await fetch(BASE + url, { headers: { 'Content-Type': 'application/json' }, ...opts });
  if (!r.ok) throw new Error(`${url}: ${r.status} ${await r.text()}`);
  return r.json();
};
const state = () => api('/api/state');
async function waitState(pred, what, timeout = 5000) {
  const t0 = Date.now();
  let st;
  while (Date.now() - t0 < timeout) {
    st = await state();
    if (pred(st)) return st;
    await new Promise((r) => setTimeout(r, 80));
  }
  throw new Error(`timed out waiting for ${what}`);
}
const upper = (s) => String(s).replace(/[a-z]+/g, (m) => m.toUpperCase());
/** Where a section button jumps from slide `cur` (state.rs section_jump_target): the start of
    the closest repetition at or before `cur`, unless the next slide starts one; with none
    before, the first one. */
function jumpTarget(item, tag, cur) {
  const T = item.slides.map((s) => upper(String(s.tag).trim()));
  const k = upper(tag);
  const exact = T.includes(k);
  const starts = T.map((t, i) => ((exact ? t === k : t.startsWith(k)) && (i === 0 || T[i - 1] !== t) ? i : -1)).filter((i) => i >= 0);
  if (starts.includes(cur + 1)) return cur + 1;
  const before = starts.filter((i) => i <= cur);
  return before.length ? before[before.length - 1] : starts[0];
}

// ---------------------------------------------------------------- setup
const built = await buildService(BASE, 25, 250);
console.log(`service: ${built.items} items, ${built.slides} slides`);
await api('/api/layers/mask', { method: 'POST', body: JSON.stringify({ mode: 'normal' }) });
let st = await state();
// A row whose song has three or more sections, for the jump bar.
const songRow = st.service.findIndex((it) => sectionButtons(it).length >= 3);
check('the test service has a song with 3+ sections', songRow >= 0, `row ${songRow}`);
const farRow = Math.min(st.service.length - 2, 20);

const browser = await chromium.launch({ executablePath: CHROME, headless: true });
const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
const page = await context.newPage();
const pageErrors = [];
page.on('pageerror', (e) => pageErrors.push(String(e)));
page.on('console', (m) => {
  if (m.type() === 'error') pageErrors.push(`console: ${m.text()}`);
});

async function dismissNotice() {
  const notice = page.locator('.display-notice button').last();
  if (await notice.isVisible().catch(() => false)) await notice.click();
}
async function chooseLayout(which) {
  await page.locator('.menu-left .menu-item').nth(1).locator('.menu-trigger').click();
  await page.locator(`.dropdown .layout-${which}`).click();
}
/** Is the element's box inside the box of `container` (or of the window)? */
async function insideBox(sel, containerSel = null) {
  return page.evaluate(
    ([s, c]) => {
      const el = document.querySelector(s);
      if (!el) return false;
      const r = el.getBoundingClientRect();
      const b = c ? document.querySelector(c).getBoundingClientRect() : { top: 0, left: 0, bottom: innerHeight, right: innerWidth };
      return r.width > 0 && r.top >= b.top - 1 && r.bottom <= b.bottom + 1 && r.left >= b.left - 1 && r.right <= b.right + 1;
    },
    [sel, containerSel]
  );
}

/** Nothing in the toolbars and headers of the panels on screen is cut off, nor a Show mask
    label, nor a library tab; no panel runs past the window. */
async function clipped() {
  return page.evaluate(() => {
    const bad = [];
    const name = (el) => el.className.split(' ').filter((c) => !c.startsWith('svelte-')).join('.');
    for (const l of document.querySelectorAll('.media-kinds span')) {
      if (l.offsetParent && l.scrollWidth > l.clientWidth + 1) bad.push(`media-kinds: "${l.textContent}" cut off`);
    }
    for (const el of document.querySelectorAll('.lib-toolbar, .deck-head, .tabs.icon-tabs, .show-sizes, .media-kinds')) {
      if (!el.offsetParent) continue;
      if (el.scrollWidth > el.clientWidth + 1) bad.push(`${name(el)}: ${el.scrollWidth} > ${el.clientWidth}`);
      const box = el.getBoundingClientRect();
      for (const b of el.querySelectorAll('button, select')) {
        const r = b.getBoundingClientRect();
        if (b.offsetParent && r.width && (r.right > box.right + 1 || r.left < box.left - 1)) bad.push(`${name(el)}: ${b.title || b.textContent.trim()} outside`);
      }
    }
    for (const p of document.querySelectorAll('.panel')) {
      if (!p.offsetParent) continue;
      const r = p.getBoundingClientRect();
      if (r.bottom > innerHeight + 1 || r.right > innerWidth + 1) bad.push(`${name(p)} runs past the window (${Math.round(r.right)}x${Math.round(r.bottom)})`);
    }
    for (const tb of document.querySelectorAll('.deck-toolbar')) {
      if (!tb.offsetParent) continue;
      const box = tb.getBoundingClientRect();
      const btns = [...tb.querySelectorAll('button, select')].filter((b) => b.offsetParent);
      const last = btns[btns.length - 1];
      const r = last?.getBoundingClientRect();
      const panel = tb.closest('section, .panel')?.className.split(' ').filter((c) => !c.startsWith('svelte-')).join('.');
      if (tb.scrollWidth > tb.clientWidth + 1 || (r && r.right > box.right + 1)) bad.push(`${panel}: ${tb.scrollWidth} > ${tb.clientWidth}`);
    }
    for (const sp of document.querySelectorAll('.mask-btn span')) if (sp.scrollWidth > sp.clientWidth + 1) bad.push(`mask label ${sp.textContent}`);
    return bad;
  });
}
async function setLanguage(lang) {
  const cur = await api('/api/settings');
  await api('/api/settings', { method: 'PUT', body: JSON.stringify({ ...cur, language: lang }) });
  await page.waitForFunction((l) => document.documentElement.lang === l || document.querySelector('.menu-left .menu-trigger')?.textContent.trim() === (l === 'bg' ? 'Файл' : 'File'), lang, { timeout: 5000 }).catch(() => {});
  await page.waitForTimeout(400);
}
const ovIds = ['o-test-1', 'o-test-2', 'o-test-3', 'o-test-4'];
async function makeOverlays() {
  for (const [i, id] of ovIds.entries()) {
    await api(`/api/overlays/${id}`, { method: 'PUT', body: JSON.stringify({ id, name: `Test overlay ${i + 1}`, items: [], obs: false, hide_when_done: false }) });
  }
}
async function removeOverlays() {
  for (const id of ovIds) await fetch(`${BASE}/api/overlays/${id}`, { method: 'DELETE' }).catch(() => {});
}
const lang0 = (await api('/api/settings')).language;

try {
  // ------------------------------------------------------------ Classic by default
  await page.goto(`${BASE}/control`);
  await page.waitForSelector('.workspace');
  await dismissNotice();
  check('Classic is the default layout', (await page.locator('.show-workspace').count()) === 0 && (await page.locator('.workspace .library-panel').count()) === 1);

  // ------------------------------------------------------------ switch to Show
  await chooseLayout('show');
  await page.waitForSelector('.show-workspace');
  check('View > Layout > Show switches the layout', await page.locator('.show-workspace').isVisible());
  check('the choice is saved on this device', (await page.evaluate(() => localStorage.getItem('ow_console_layout'))) === 'show');
  const blocks = await page.locator('.show-block[data-row]').count();
  const cards = await page.locator('.show-block[data-row] .sg-card').count();
  check('one block per service item', blocks === built.items, `${blocks} blocks`);
  check('every slide is a card', cards === built.slides, `${cards} cards`);
  { const n = await page.locator('.show-block[data-row] .sg-card .sg-strip').count(); check('cards carry a section strip', n === built.slides, `${n} strips`); }

  // ------------------------------------------------------------ click a slide: that item goes live
  const card = page.locator(`.show-block[data-row="${songRow}"] .sg-card[data-idx="1"]`);
  await card.scrollIntoViewIfNeeded();
  await card.click();
  st = await waitState(
    (s) => s.active_service_index === songRow && s.layers.slide.slide_index === 1 && s.layers.slide.item?.id === s.service[songRow].id,
    'the clicked slide to be live'
  );
  check('a click in the Show grid puts that item and slide live (/api/state)', true, `row ${songRow}, slide 1`);
  await page.waitForSelector(`.show-block[data-row="${songRow}"].live-block .sg-card.selected[data-idx="1"]`);
  const dot = await page.locator(`.show-block[data-row="${songRow}"] .sg-card.selected`).evaluate((el) => getComputedStyle(el, '::after').backgroundColor);
  check('the live card has the red live dot', /^rgb\(239, 68, 68/.test(dot), dot);

  // A second click in the same item only steps the live slide.
  const card3 = page.locator(`.show-block[data-row="${songRow}"] .sg-card[data-idx="3"]`);
  await card3.click();
  st = await waitState((s) => s.layers.slide.slide_index === 3 && s.active_service_index === songRow, 'slide 3 live');
  check('a click in the live item steps it', true);

  // ------------------------------------------------------------ keyboard stepping stays
  await page.evaluate(() => document.activeElement?.blur());
  await page.keyboard.press('ArrowDown');
  st = await waitState((s) => s.layers.slide.slide_index === 4, 'ArrowDown to step live');
  check('ArrowDown still steps Live', true);
  await page.keyboard.press('ArrowUp');
  st = await waitState((s) => s.layers.slide.slide_index === 3, 'ArrowUp to step back');
  check('ArrowUp still steps back', true);

  // ------------------------------------------------------------ a stale focused card: Enter / Space
  // Click a card (Chrome focuses the button), then Live moves to another item elsewhere (a
  // clicker, the phone). Enter or Space must not press the old card and pull Live back.
  {
    const otherRow = songRow === 1 ? 2 : 1;
    await page.locator(`.show-block[data-row="${songRow}"] .sg-card[data-idx="2"]`).click();
    await waitState((s) => s.active_service_index === songRow && s.layers.slide.slide_index === 2, 'slide 2 live');
    await api(`/api/service/${otherRow}/select`, { method: 'POST', body: JSON.stringify({ live: true }) });
    await page.waitForSelector(`.show-block[data-row="${otherRow}"].live-block`);
    for (const key of ['Enter', 'Space']) {
      await page.keyboard.press(key);
      await page.waitForTimeout(500);
      const s = await state();
      const ok = s.active_service_index === otherRow && s.layers.slide.item?.id === s.service[otherRow].id;
      check(`${key} after Live moved elsewhere doesn't put the clicked card back live`, ok, `live row ${s.active_service_index}, slide ${s.layers.slide.slide_index}`);
      await api(`/api/service/${otherRow}/select`, { method: 'POST', body: JSON.stringify({ live: true }) });
    }
    // Put the song back live for the next checks.
    await api(`/api/service/${songRow}/select`, { method: 'POST', body: JSON.stringify({ live: true }) });
    await api('/api/live/slide/3', { method: 'POST' });
    await page.waitForSelector(`.show-block[data-row="${songRow}"] .sg-card.selected[data-idx="3"]`);
  }

  // ------------------------------------------------------------ a Live step leaves the other items alone
  {
    const muts = await page.evaluate(async () => {
      const blocks = [...document.querySelectorAll('.show-block[data-row]:not(.live-block)')];
      let n = 0;
      const mo = new MutationObserver((l) => (n += l.length));
      for (const b of blocks) mo.observe(b, { subtree: true, childList: true, attributes: true, characterData: true });
      window.__owMo = { mo, get: () => n };
      return blocks.length;
    });
    await page.evaluate(() => document.activeElement?.blur());
    await page.keyboard.press('ArrowDown');
    await waitState((s) => s.layers.slide.slide_index === 4, 'ArrowDown');
    await page.waitForSelector(`.show-block[data-row="${songRow}"] .sg-card.selected[data-idx="4"]`);
    await page.keyboard.press('ArrowUp');
    await waitState((s) => s.layers.slide.slide_index === 3, 'ArrowUp');
    await page.waitForSelector(`.show-block[data-row="${songRow}"] .sg-card.selected[data-idx="3"]`);
    const n = await page.evaluate(() => { window.__owMo.mo.disconnect(); return window.__owMo.get(); });
    check('a Live step changes nothing in the other items\' cards', n === 0, `${muts} blocks watched, ${n} DOM changes`);
  }

  // ------------------------------------------------------------ the grid follows the live slide
  await page.locator('.show-scroll').evaluate((el) => (el.scrollTop = 0));
  await api(`/api/service/${farRow}/select`, { method: 'POST', body: JSON.stringify({ live: true }) });
  await api('/api/live/slide/2', { method: 'POST' });
  await page.waitForSelector(`.show-block[data-row="${farRow}"] .sg-card.selected[data-idx="2"]`);
  await page.waitForTimeout(400);
  check('the grid scrolls to a live slide changed elsewhere', await insideBox(`.show-block[data-row="${farRow}"] .sg-card.selected`, '.show-scroll'), `row ${farRow}`);

  // ------------------------------------------------------------ jump bar in Show
  await page.locator(`.show-block[data-row="${songRow}"] .sg-card[data-idx="0"]`).click();
  st = await waitState((s) => s.active_service_index === songRow && s.layers.slide.slide_index === 0, 'song back live');
  const bar = '.show-side .section-bar';
  await page.waitForSelector(`${bar} .section-btn`);
  const tags = await page.locator(`${bar} .section-btn`).allTextContents();
  const expectTags = sectionButtons(st.layers.slide.item).map((b) => b.tag);
  check('jump bar: one button per section, in order', JSON.stringify(tags.map((x) => x.trim())) === JSON.stringify(expectTags), tags.join(' '));
  // The page hears about the change over its WebSocket a moment after /api/state answers.
  await page.waitForFunction(([b, tag]) => document.querySelector(`${b} .section-btn.active`)?.textContent.trim() === tag, [bar, expectTags[0]], { timeout: 3000 }).catch(() => {});
  check('jump bar: the live section is lit', (await page.locator(`${bar} .section-btn.active`).innerText()).trim() === expectTags[0]);
  const target = expectTags[expectTags.length - 1];
  await page.locator(`${bar} .section-btn`, { hasText: target }).first().click();
  const want = jumpTarget(st.layers.slide.item, target, st.layers.slide.slide_index);
  st = await waitState((s) => s.layers.slide.slide_index === want, `jump to ${target}`);
  check(`jump bar: ${target} jumps live to its closest repetition`, true, `slide ${want}`);
  await page.waitForFunction((t) => document.querySelector('.show-side .section-bar .section-btn.active')?.textContent.trim() === t, target);
  check('jump bar: the new section is lit', (await page.locator(`${bar} .section-btn[aria-pressed="true"]`).count()) === 1);

  // ------------------------------------------------------------ Show / Black / Theme / Clear
  for (const [cls, mode] of [['mask-black', 'black'], ['mask-theme', 'theme'], ['mask-show', 'normal']]) {
    check(`${cls} is on screen at 1280x800`, await insideBox(`.show-side .${cls}`));
    await page.locator(`.show-side .${cls}`).click();
    await waitState((s) => s.layers.mask === mode, `mask ${mode}`);
    await page.waitForSelector(`.show-side .${cls}.on`);
    check(`${cls} sets the mask to ${mode}`, true);
  }
  // Black again toggles back to the slide, as the "." key does.
  await page.locator('.show-side .mask-black').click();
  await waitState((s) => s.layers.mask === 'black', 'black');
  await page.locator('.show-side .mask-black').click();
  await waitState((s) => s.layers.mask === 'normal', 'black toggled off');
  check('Black toggles back to the slide', true);

  // ------------------------------------------------------------ next slide
  check('the next slide is shown', (await page.locator('.show-next .sg-card').count()) === 1);

  // ------------------------------------------------------------ library and preview area
  check('Show: the library is on screen, under the service list', await page.locator('.show-left .library-panel').isVisible() && await page.locator('.show-left .service-panel').isVisible() &&
    (await page.evaluate(() => document.querySelector('.show-left .service-panel').getBoundingClientRect().bottom <= document.querySelector('.show-left .library-panel').getBoundingClientRect().top)));
  check('Show: no preview area before anything is picked', (await page.locator('.show-preview').count()) === 0);
  check('Show: no library drawer any more', (await page.locator('.show-drawer, .show-lib-btn').count()) === 0);
  // A click on a service row brings its slides into view; it doesn't open the preview area.
  {
    const svcRow = Math.min(st.service.length - 1, 22);
    await page.locator('.show-left .service-item-row').nth(svcRow).click();
    await page.waitForTimeout(400);
    check('Show: a click on a service row scrolls its slides into view', await insideBox(`.show-block[data-row="${svcRow}"] .show-item-head`, '.show-scroll'));
    check('Show: ... and leaves the preview area closed', (await page.locator('.show-preview').count()) === 0);
  }
  // Keys typed in the library search are typing, not console shortcuts.
  {
    const s0 = await state();
    const search = page.locator('.show-left .library-panel input[type="search"]').first();
    await search.click();
    for (const k of ['ArrowDown', 'ArrowUp', 'Space', 'Period', 'KeyB']) await page.keyboard.press(k);
    await page.waitForTimeout(400);
    const s1 = await state();
    check('Show: keys in the library search never step Live or blank the screen',
      s1.layers.slide.slide_index === s0.layers.slide.slide_index && s1.active_service_index === s0.active_service_index && s1.layers.mask === s0.layers.mask,
      `slide ${s0.layers.slide.slide_index} -> ${s1.layers.slide.slide_index}, mask ${s1.layers.mask}`);
    await search.fill('');
    await search.dispatchEvent('input');
    await page.evaluate(() => document.activeElement?.blur());
    await page.waitForTimeout(300);
  }
  const s00 = await state();
  const before = s00.service.length;
  const oldIds = new Set(s00.service.map((x) => x.id));
  await page.waitForSelector('.show-left .library-panel .compact-row');
  // The library toolbar's Add to service, as in Classic (the song is selected by a click).
  await page.locator('.show-left .library-panel .compact-row').first().click();
  await page.locator('.show-left .library-panel .lib-toolbar button').nth(6).click(); // Add to service
  st = await waitState((s) => s.service.length === before + 1, 'a song added from the library');
  const newAt = st.service.findIndex((x) => !oldIds.has(x.id));
  const liveAt0 = s00.active_service_index;
  check('the library adds a song right after the live item', newAt === (liveAt0 == null ? before : liveAt0 + 1), `row ${newAt}, live ${liveAt0}`);
  await page.waitForFunction((n) => document.querySelectorAll('.show-block[data-row]').length === n, before + 1);
  check('the new item appears in the Show grid', true);
  await api(`/api/service/remove/${newAt}`, { method: 'POST' });
  await page.waitForFunction((n) => document.querySelectorAll('.show-block[data-row]').length === n, before);
  check('a single click in the song list only selects (as in Classic)', (await page.locator('.show-preview').count()) === 0);
  // A double click previews: the preview area opens under the slides with that song.
  const pickRow = page.locator('.show-left .library-panel .compact-row').nth(1);
  await pickRow.dblclick();
  await page.waitForSelector('.show-preview .sg-card');
  const pv = (await state()).preview.item;
  check('a pick in the library opens the preview area', await page.locator('.show-mid .show-preview').isVisible());
  check('the preview area shows the picked song, one card per slide', (await page.locator('.show-preview .sg-card').count()) === pv.slides.length &&
    (await page.locator('.show-preview .deck-title strong').innerText()).trim() === pv.title, pv.title);
  check('the preview area sits under the service slides', await page.evaluate(() =>
    document.querySelector('.show-panel').getBoundingClientRect().bottom <= document.querySelector('.show-preview').getBoundingClientRect().top));
  check('the service slides keep most of the middle', await page.evaluate(() =>
    document.querySelector('.show-panel').getBoundingClientRect().height > document.querySelector('.show-preview').getBoundingClientRect().height));
  // A click on a card picks that slide of the Preview; Live doesn't move.
  {
    const s0 = await state();
    await page.locator('.show-preview .sg-card[data-idx="1"]').click();
    const s1 = await waitState((s) => s.preview.slide_index === 1, 'preview slide 1');
    check('a click in the preview area picks the Preview slide, not Live', s1.layers.slide.item?.id === s0.layers.slide.item?.id && s1.layers.slide.slide_index === s0.layers.slide.slide_index);
    await page.evaluate(() => document.activeElement?.blur());
  }
  // Add to service from the preview area: in Show it goes right after the live service item.
  const liveAt = (await state()).active_service_index;
  const addAt = liveAt == null ? before : liveAt + 1;
  await page.locator('.show-preview .pv-add').click();
  st = await waitState((s) => s.service.length === before + 1 && s.service[addAt]?.title === pv.title, 'the previewed song added');
  check('the preview area adds its song right after the live item', true, `row ${addAt}`);
  await page.waitForFunction((n) => document.querySelectorAll('.show-block[data-row]').length === n, before + 1);
  await api(`/api/service/remove/${addAt}`, { method: 'POST' });
  await page.waitForFunction((n) => document.querySelectorAll('.show-block[data-row]').length === n, before);
  // Send live from the preview area, at the picked slide.
  await page.locator('.show-preview .pv-live').click();
  st = await waitState((s) => s.layers.slide.item?.title === pv.title && s.layers.slide.slide_index === 1, 'the previewed song live');
  check('Send live in the preview area puts the previewed song live at its slide', true);
  await page.waitForSelector('.show-block.live-block .show-item-meta');
  check('... and the grid marks one item live', (await page.locator('.show-block.live-block').count()) === 1);
  // A double click on a card sends that slide live.
  await page.locator('.show-preview .sg-card[data-idx="0"]').dblclick();
  await waitState((s) => s.layers.slide.item?.title === pv.title && s.layers.slide.slide_index === 0, 'double click: slide 0 live');
  check('a double click in the preview area sends that slide live', true);
  // Enter with nothing focused sends the Preview live (OpenLP), while the preview area is open.
  await api(`/api/service/${songRow}/select`, { method: 'POST', body: JSON.stringify({ live: true }) });
  await page.waitForSelector(`.show-block[data-row="${songRow}"].live-block`);
  await page.evaluate(() => document.activeElement?.blur());
  await page.keyboard.press('Enter');
  await waitState((s) => s.layers.slide.item?.title === pv.title, 'Enter: preview live');
  check('Enter with the preview area open sends the Preview live', true);
  // Its close button closes it; the Preview button in the header opens it again.
  await page.locator('.show-preview .pv-close').click();
  check('the close button closes the preview area', (await page.locator('.show-preview').count()) === 0);
  check('... and the service slides take the whole middle again', await page.evaluate(() => {
    const m = document.querySelector('.show-mid').getBoundingClientRect();
    const p = document.querySelector('.show-panel').getBoundingClientRect();
    return Math.abs(m.height - p.height) < 2;
  }));
  {
    await api(`/api/service/${songRow}/select`, { method: 'POST', body: JSON.stringify({ live: true }) });
    await page.waitForSelector(`.show-block[data-row="${songRow}"].live-block`);
    await page.evaluate(() => document.activeElement?.blur());
    await page.keyboard.press('Enter');
    await page.waitForTimeout(500);
    const s = await state();
    check('Enter with the preview area closed doesn\'t send the Preview live', s.active_service_index === songRow && s.layers.slide.item?.id === s.service[songRow].id);
  }
  await page.locator('.show-preview-btn').click();
  await page.waitForSelector('.show-preview .sg-card');
  check('the header\'s Preview button opens the preview area again', true);
  await page.locator('.show-preview-btn').click();
  check('... and closes it', (await page.locator('.show-preview').count()) === 0);

  // ------------------------------------------------------------ the split bars
  {
    const libH = () => page.evaluate(() => document.querySelector('.show-left .library-panel').getBoundingClientRect().height);
    const h0 = await libH();
    const bar = await page.locator('.show-left .split-bar').boundingBox();
    await page.mouse.move(bar.x + bar.width / 2, bar.y + bar.height / 2);
    await page.mouse.down();
    await page.mouse.move(bar.x + bar.width / 2, bar.y + bar.height / 2 + 90, { steps: 5 });
    await page.mouse.up();
    await page.waitForTimeout(200);
    const h1 = await libH();
    const saved = await page.evaluate(() => localStorage.getItem('ow_show_split_library'));
    check('dragging the bar between service and library resizes them', h1 < h0 - 60, `${Math.round(h0)} -> ${Math.round(h1)} px`);
    check('... and the split is remembered on this device', saved != null && Math.abs(Number(saved) - 0.55) > 0.05, saved);
    // From the keyboard: Up on the focused bar moves it and doesn't step Live.
    const s0 = await state();
    await page.locator('.show-left .split-bar').focus();
    await page.keyboard.press('ArrowUp');
    await page.waitForTimeout(300);
    const h2 = await libH();
    const s1 = await state();
    check('the split bar moves with the arrow keys, and they don\'t step Live', h2 > h1 + 10 && s1.layers.slide.slide_index === s0.layers.slide.slide_index, `${Math.round(h1)} -> ${Math.round(h2)} px`);
    await page.evaluate(() => document.activeElement?.blur());
    await page.reload();
    await page.waitForSelector('.show-left .library-panel');
    await page.waitForTimeout(300);
    check('the split survives a reload', Math.abs((await libH()) - h2) < 3);
    await page.evaluate(() => localStorage.removeItem('ow_show_split_library'));
    await page.reload();
    await page.waitForSelector('.show-workspace');
    await dismissNotice();
  }

  // ------------------------------------------------------------ Escape and the preview area
  // Escape bound to Show Desktop (OpenLP's alternate key): with the preview area open it only
  // closes the area; in the library search it is the field's own (clears the search) and neither
  // closes the area nor blanks the screen; with nothing open it is the shortcut.
  {
    const saved = await api('/api/settings');
    const plain = { ...(saved.shortcuts || {}) };
    delete plain.desktop;
    const shortcuts = { ...plain, desktop: ['D', 'Escape'] };
    await api('/api/settings', { method: 'PUT', body: JSON.stringify({ ...saved, shortcuts }) });
    await page.waitForTimeout(400);
    await api('/api/layers/mask', { method: 'POST', body: JSON.stringify({ mode: 'normal' }) });
    for (const where of ['grid', 'library search', 'preview card']) {
      await page.locator('.show-left .library-panel .compact-row').nth(2).dblclick();
      await page.waitForSelector('.show-preview .sg-card');
      if (where === 'library search') await page.locator('.show-left .library-panel input[type="search"]').first().focus();
      if (where === 'preview card') await page.locator('.show-preview .sg-card').first().click();
      await page.keyboard.press('Escape');
      await page.waitForTimeout(400);
      const s = await state();
      if (where === 'library search') {
        check('Escape (library search) leaves the preview area open', (await page.locator('.show-preview').count()) === 1);
        await page.evaluate(() => document.activeElement?.blur());
        await page.keyboard.press('Escape');
        await page.waitForTimeout(300);
      } else {
        check(`Escape (${where}) closes the preview area`, (await page.locator('.show-preview').count()) === 0);
      }
      check(`Escape (${where}) with the preview area open leaves the projector alone`, s.layers.mask === 'normal', s.layers.mask);
    }
    await page.evaluate(() => document.activeElement?.blur());
    // Enter on a Show grid card that was just clicked (so it is live and has the focus) sends the
    // open preview live, as on any other slide card; it doesn't press the card again.
    {
      await page.locator('.show-left .library-panel .compact-row').nth(3).dblclick();
      await page.waitForSelector('.show-preview .sg-card');
      const want = (await state()).preview?.item?.title;
      await page.locator(`.show-block[data-row="${songRow}"] .sg-card[data-idx="0"]`).click();
      await page.waitForTimeout(300);
      await page.keyboard.press('Enter');
      await page.waitForTimeout(500);
      const got = (await state()).layers?.slide?.item?.title;
      check('Show: Enter on a clicked grid card sends the open preview live', !!want && got === want, `${got} vs ${want}`);
      await page.keyboard.press('Escape');
      await page.evaluate(() => document.activeElement?.blur());
    }
    // The Show grid's slide menu offers Quick edit for a song, with that slide's own text.
    {
      const lang = (await api('/api/settings')).language || 'en';
      const label = tr(lang, 'quick_edit_slide');
      await page.locator(`.show-block[data-row="${songRow}"] .sg-card[data-idx="1"]`).click({ button: 'right' });
      await page.waitForSelector('.ctx-menu');
      const qe = page.locator('.ctx-menu button', { hasText: label });
      check('Show grid: the slide menu of a song has Quick edit', (await qe.count()) === 1);
      if (await qe.count()) {
        await qe.click();
        await page.waitForSelector('.ow-dialog textarea');
        const want = (await state()).service[songRow].slides[1].raw_text;
        const got = await page.locator('.ow-dialog textarea').inputValue();
        check('Show grid: Quick edit opens on the right-clicked slide', got === want, `${JSON.stringify(got.slice(0, 30))} vs ${JSON.stringify(want.slice(0, 30))}`);
        await page.keyboard.press('Escape'); // unchanged text: closes without asking
        await page.waitForSelector('.ow-dialog textarea', { state: 'detached' });
      }
    }
    // A slide menu open: Escape closes it and nothing else.
    await page.locator(`.show-block[data-row="${songRow}"] .sg-card[data-idx="0"]`).click({ button: 'right' });
    await page.waitForSelector('.ctx-menu');
    await page.keyboard.press('Escape');
    await page.waitForTimeout(400);
    check('Escape with a slide menu open closes it and leaves the projector alone', (await page.locator('.ctx-menu').count()) === 0 && (await state()).layers.mask === 'normal');
    await page.evaluate(() => document.activeElement?.blur());
    await page.keyboard.press('Escape');
    await waitState((s) => s.layers.mask === 'desktop', 'Escape as Show Desktop');
    check('Escape with nothing open is the Show Desktop shortcut', true);
    await api('/api/layers/mask', { method: 'POST', body: JSON.stringify({ mode: 'normal' }) });
    await api('/api/settings', { method: 'PUT', body: JSON.stringify({ ...saved, shortcuts: plain }) });
    await page.waitForTimeout(300);
  }
  check('Blank/Black stay on screen with the preview area closed', await insideBox('.show-side .mask-black'));

  // ------------------------------------------------------------ survives a reload
  await page.reload();
  await page.waitForSelector('.workspace');
  check('Show survives a reload', (await page.locator('.show-workspace').count()) === 1);

  // ------------------------------------------------------------ 1280x800: nothing cut off (en and bg)
  // Four overlays in the compact list under Next; a song live (with its jump bar); the preview
  // area closed, then open with a song (its toolbar has "Edit song").
  await makeOverlays();
  await page.waitForFunction(() => document.querySelectorAll('.show-side .ov-row').length >= 4, null, { timeout: 5000 }).catch(() => {});
  await api(`/api/service/${songRow}/select`, { method: 'POST', body: JSON.stringify({ live: true }) });
  await api('/api/live/slide/2', { method: 'POST' });
  await page.waitForSelector(`.show-block[data-row="${songRow}"] .sg-card.selected[data-idx="2"]`);
  for (const lang of ['en', 'bg']) {
    await setLanguage(lang);
    const next = await page.evaluate(() => {
      const c = document.querySelector('.show-next .sg-card')?.getBoundingClientRect();
      const n = document.querySelector('.show-next').getBoundingClientRect();
      const side = document.querySelector('.show-side').getBoundingClientRect();
      if (!c) return null;
      return { ok: c.height > 40 && c.top >= n.top - 1 && c.bottom <= n.bottom + 1 && c.bottom <= side.bottom + 1 && c.bottom <= innerHeight, card: [Math.round(c.top), Math.round(c.bottom)], next: [Math.round(n.top), Math.round(n.bottom)] };
    });
    check(`[${lang}] Show 1280x800: the Next card is whole with 4 overlays listed`, next?.ok, JSON.stringify(next));
    check(`[${lang}] Show 1280x800: the overlays are listed under it`, (await page.locator('.show-side .ov-row').count()) >= 4);
    const bad0 = await clipped();
    check(`[${lang}] Show 1280x800: nothing cut off (library, service, slides, live)`, bad0.length === 0, bad0.join('; '));
    await page.locator('.show-left .library-panel .compact-row').first().dblclick();
    await page.waitForSelector('.show-preview .deck-toolbar .text-btn');
    await page.waitForTimeout(300);
    const bad = await clipped();
    check(`[${lang}] Show 1280x800 with the preview area: nothing cut off`, bad.length === 0, bad.join('; '));
    // Send live and Add to service keep their labels at 1280x800.
    const labels = await page.evaluate(() => [...document.querySelectorAll('.show-preview .pv-live .tb-label, .show-preview .pv-add .tb-label')].filter((l) => l.offsetParent && l.scrollWidth <= l.clientWidth + 1).length);
    check(`[${lang}] Show 1280x800: the preview area's Send live and Add to service have their labels`, labels === 2, `${labels} of 2`);
    const tabBad = [];
    for (const [i, tab] of ['bibles', 'custom', 'media'].entries()) {
      await page.locator('.show-left .library-panel .icon-tabs button').nth(i + 1).click();
      await page.waitForTimeout(250);
      for (const x of await clipped()) tabBad.push(`${tab}: ${x}`);
    }
    // The Media tab's three kinds: video, images, presentations.
    for (const [i, kind] of ['images', 'presentations', 'video'].entries()) {
      await page.locator('.show-left .library-panel .media-kinds button').nth([1, 2, 0][i]).click();
      await page.waitForTimeout(250);
      for (const x of await clipped()) tabBad.push(`media/${kind}: ${x}`);
    }
    check(`[${lang}] Show 1280x800: every library tab fits (Bible, custom, media, images, presentations)`, tabBad.length === 0, tabBad.join('; '));
    await page.locator('.show-left .library-panel .icon-tabs button').first().click();
    await page.keyboard.press('Escape');
    await page.waitForSelector('.show-preview', { state: 'detached' });
  }
  await setLanguage(lang0 || 'en');

  // ------------------------------------------------------------ narrow screen: one row that scrolls
  await page.setViewportSize({ width: 700, height: 1000 });
  await page.waitForTimeout(300);
  const rows = await page.evaluate(() => {
    const b = document.querySelector('.show-side .section-bar');
    if (!b) return null;
    const tops = new Set([...b.querySelectorAll('.section-btn')].map((x) => x.offsetTop));
    return { rows: tops.size, overflowX: getComputedStyle(b).overflowX };
  });
  check('narrow screen: the jump bar is one row that scrolls sideways', rows && rows.rows === 1 && rows.overflowX === 'auto', JSON.stringify(rows));
  await page.setViewportSize({ width: 1280, height: 800 });

  // ------------------------------------------------------------ back to Classic
  await chooseLayout('classic');
  await page.waitForSelector('.workspace .library-panel');
  check('View > Layout > Classic switches back', (await page.locator('.show-workspace').count()) === 0);
  check('Classic is saved', (await page.evaluate(() => localStorage.getItem('ow_console_layout'))) === 'classic');
  const cbar = '.live-panel .section-bar';
  await page.waitForSelector(`${cbar} .section-btn`);
  const ctags = (await page.locator(`${cbar} .section-btn`).allTextContents()).map((x) => x.trim());
  check('Classic: the jump bar sits in the Live panel', ctags.length >= 3, ctags.join(' '));
  const ctarget = ctags[1];
  st = await state();
  const cwant = jumpTarget(st.layers.slide.item, ctarget, st.layers.slide.slide_index);
  await page.locator(`${cbar} .section-btn`).nth(1).click();
  st = await waitState((s) => s.layers.slide.slide_index === cwant, `Classic jump to ${ctarget}`);
  await page.waitForFunction((t) => document.querySelector('.live-panel .section-bar .section-btn.active')?.textContent.trim() === t, ctarget);
  check(`Classic: ${ctarget} jumps and lights`, true);

  // ------------------------------------------------------------ Classic 1280x800: toolbars whole
  await page.locator('.workspace .library-panel .compact-row').first().dblclick();
  await page.waitForSelector('.workspace .deck-panel .deck-toolbar .text-btn');
  for (const lang of ['en', 'bg']) {
    await setLanguage(lang);
    const bad = await clipped();
    check(`[${lang}] Classic 1280x800: no toolbar cut off (Live's last mask button on screen)`, bad.length === 0, bad.join('; '));
    check(`[${lang}] Classic 1280x800: Blank to black is inside the window`, await insideBox('.live-panel .deck-toolbar .icon-btn:last-child'));
  }
  await setLanguage(lang0 || 'en');

  // ------------------------------------------------------------ Classic: Service and Themes hidden
  {
    const cur = await api('/api/settings');
    await api('/api/settings', { method: 'PUT', body: JSON.stringify({ ...cur, show_service: false, show_themes: false }) });
    await page.waitForFunction(() => !document.querySelector('.workspace .service-panel'), null, { timeout: 5000 }).catch(() => {});
    check('Classic: with Service and Themes hidden the overlays stay', await page.locator('.workspace .right-col .ov-panel').isVisible());
    check('Classic: ... and their list is whole', (await page.locator('.workspace .right-col .ov-row').count()) >= 4);
    const now = await api('/api/settings');
    await api('/api/settings', { method: 'PUT', body: JSON.stringify({ ...now, show_service: cur.show_service ?? true, show_themes: cur.show_themes ?? true }) });
    await page.waitForSelector('.workspace .service-panel');
  }
  await page.reload();
  await page.waitForSelector('.workspace .library-panel');
  check('Classic survives a reload', (await page.locator('.show-workspace').count()) === 0);
} catch (e) {
  check('test run', false, e.message);
} finally {
  await removeOverlays();
  check('no page errors', pageErrors.length === 0, pageErrors.slice(0, 5).join(' | '));
  await browser.close();
}

console.log(`\n${results.length - failed} passed, ${failed} failed`);
process.exit(failed ? 1 : 0);
