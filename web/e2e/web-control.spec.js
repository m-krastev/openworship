// A live web page in its own window, steered from the console: here a real Chromium without a
// window on the screen (e2e/server.mjs, real-browser.txt).
import { chromium } from '@playwright/test';
import { test, expect, openConsole, clippedIn, dataDir, evidence } from './helpers.js';
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';

const row = (i, inside) => `<div style="position:absolute;top:${i * 30 + 10}vh;left:10vw;width:80vw;height:20vh">${inside}</div>`;
const html = (title, color) => `<!doctype html><meta charset="utf-8"><title>${title}</title>
  <style>body{margin:0;height:400vh;font:40px sans-serif;background:linear-gradient(${color},#fff)}a{display:block;height:100%;background:#fff;border:2px solid #333}</style>
  ${row(0, '<a href="/program">Програма</a>')}${row(1, '<a href="/program" target="_blank">В нов прозорец</a>')}${row(2, '<a href="/own">Към OpenWorship</a>')}
  <script>
    const say = () => fetch('/at?' + [location.pathname, Math.round(scrollY / innerHeight * 100), innerWidth].join());
    for (const e of ['scrollend', 'resize', 'pageshow']) addEventListener(e, say);
  </script>`;

const real = () => path.join(dataDir(), '..', 'real-browser.txt');
let server;
let site;
let requests;
test.skip(() => !fs.existsSync(chromium.executablePath()), 'only the headless shell is installed');
test.beforeEach(async ({ baseURL }) => {
  requests = [];
  server = http.createServer((req, res) => {
    requests.push(req.url);
    if (req.url === '/own') return res.writeHead(302, { Location: `${baseURL}/control` }).end();
    if (req.url.startsWith('/at')) return res.writeHead(204).end();
    res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' }).end(html(req.url === '/' ? 'Дарения' : 'Програма', req.url === '/' ? '#9cf' : '#fc9'));
  });
  await new Promise((r) => server.listen(0, '127.0.0.1', r));
  site = `http://127.0.0.1:${server.address().port}`;
  fs.writeFileSync(real(), chromium.executablePath());
});
test.afterEach(async ({ api }) => {
  fs.rmSync(real());
  await api.post('/api/layers/clear/all');
  server.closeAllConnections();
  server.close();
});

const places = (p) => requests.filter((r) => r.startsWith(`/at?${p},`)).map((r) => r.split(',').slice(1).map(Number));
/** The page `p` said that it is scrolled to about `y` percent of a screen. */
const scrolledTo = (p, y) => expect.poll(() => places(p).at(-1)?.[0] ?? -1, `${p} at ${y}`).toBeGreaterThan(y - 4);
const makeItem = (api, page) => api.post('/api/web/item', { url: `${site}/`, title: 'Дарения', ...page });

test('an old picture is dimmed and takes no clicks; a click shows, and the pointer brings a new one', async ({ page, api, lang, t }, info) => {
  await openConsole(page, lang);
  await api.post('/api/service/add', await makeItem(api, { window: true }));
  await api.goLive(0);
  const picture = page.locator('.live-panel .web-picture');
  await expect(picture).toBeVisible({ timeout: 20_000 });
  const acts = [];
  page.on('request', (r) => r.url().endsWith('/api/web/act') && acts.push(r.postDataJSON().do));
  await page.waitForTimeout(2000);
  await picture.hover({ position: { x: 5, y: 80 } });
  await page.waitForTimeout(2500);
  expect(acts.length).toBeGreaterThanOrEqual(2);
  expect(new Set(acts)).toEqual(new Set(['look']));
  // Beside the links nothing changes, so the mark stays a while.
  await picture.click({ position: { x: 5, y: 80 } });
  await expect(page.locator('.live-panel .web-mark')).toBeVisible();
  await evidence(page, info, 'mark');
  await expect(page.locator('.live-panel .web-mark')).toHaveCount(0);

  await page.route('**/api/web/picture*', (r) => r.abort());
  await api.post('/api/web/act', { of: 'live', item: (await api.state()).web.item_id, do: 'down' });
  await expect(picture).toHaveClass(/old/);
  await expect(page.locator('.live-panel .web-old')).toHaveText(t('web_picture_old'));
  await evidence(page, info, 'old');
  const clicks = () => acts.filter((a) => a === 'click').length;
  const before = clicks();
  await picture.click({ position: { x: 100, y: 30 } });
  await page.waitForTimeout(300);
  expect(clicks()).toBe(before);
  await page.unroute('**/api/web/picture*');
  await expect(picture).not.toHaveClass(/old/);
});

test('live and unused in Preview it rests there; one button brings it back', async ({ page, api, lang, t }, info) => {
  await page.clock.install();
  await openConsole(page, lang);
  const item = await makeItem(api, { window: true });
  await api.post('/api/service/add', item);
  await api.post('/api/preview', { item, slide_index: 0 });
  const preview = page.locator('.deck-panel:not(.live-panel)');
  await expect(preview.locator('.web-picture')).toBeVisible({ timeout: 20_000 });
  await api.goLive(0);
  await expect(page.locator('.live-panel .web-picture')).toBeVisible({ timeout: 20_000 });
  const resume = preview.getByRole('button', { name: t('web_resume') });
  await expect(resume).toHaveCount(0);
  const tall = async () => (await preview.locator('.web-controls').boundingBox()).height;
  const before = await tall();
  await page.clock.fastForward(31_000);
  await api.post('/api/web/act', { of: 'preview', item: item.id, do: 'down' }); // a new picture: it looks at the time
  await expect(resume).toBeVisible();
  expect(await tall()).toBe(before);
  expect(await clippedIn(page, '.web-controls')).toEqual([]);
  await evidence(page, info, 'resting');
  // Its browser takes long to start: it doesn't go to rest before there is anything to see.
  let hold = true;
  await page.route('**/api/web/picture?of=preview*', (r) => (hold ? r.fulfill({ status: 204 }) : r.continue()));
  await resume.click();
  await expect(resume).toHaveCount(0);
  for (let i = 0; i < 3; i++) {
    await page.clock.fastForward(20_000);
    await page.waitForTimeout(100);
    await expect(resume).toHaveCount(0);
  }
  hold = false;
  await page.clock.fastForward(1000);
  await expect(preview.getByRole('button', { name: t('web_down'), exact: true })).toBeEnabled({ timeout: 20_000 });
  await expect(resume).toHaveCount(0);
});

test('a page that is open but cannot be controlled: that is said, not while it still connects', async ({ page, api, lang, t }, info) => {
  // A browser that names a port where nobody answers, after a while.
  const deaf = path.join(dataDir(), '..', 'deaf.sh');
  fs.writeFileSync(deaf, `#!/bin/sh\nfor a; do case "$a" in --user-data-dir=*) dir="\${a#*=}";; esac; done\nsleep 3\nprintf '9\\n/devtools/browser/x' > "$dir/DevToolsActivePort"\nexec sleep 300\n`, { mode: 0o755 });
  fs.writeFileSync(real(), deaf);
  await openConsole(page, lang);
  await api.post('/api/service/add', await makeItem(api, { window: true }));
  await api.goLive(0);
  await api.waitState((s) => s.web?.state === 'shown', 'the window');
  const said = page.locator('.live-panel .web-unreachable');
  await page.waitForTimeout(500);
  await expect(said).toHaveCount(0);
  await expect(said).toHaveText(t('web_unreachable'), { timeout: 15_000 });
  expect((await api.state()).web.state).toBe('shown');
  await evidence(page, info, 'unreachable');
});

for (const layout of ['classic', 'show']) {
  test.describe(layout, () => {
    test.use({ layout });

    test('a page in its own window is scrolled, clicked and zoomed from its picture', async ({ page, api, lang, t }, info) => {
      await openConsole(page, lang);
      await api.post('/api/service/add', await makeItem(api, { window: true, zoom: 125 }));
      // Black, Theme and Desktop are where they always are, whatever the page does.
      const live = page.locator('.live-panel');
      const row = async () => (await live.locator(layout === 'show' ? '.mask-row' : '.deck-toolbar').boundingBox()).y;
      const usual = await row();
      await api.goLive(0);
      const picture = live.locator('.web-picture');
      await expect(live.locator('.web-controls')).toBeVisible();
      const connecting = await row();
      await expect(picture).toBeVisible({ timeout: 20_000 });
      expect(await row()).toBe(connecting);
      if (layout === 'show') expect(connecting).toBe(usual);
      await expect(live.locator('.web-percent')).toHaveText('125%');
      await expect.poll(() => places('/').at(-1)?.[1]).toBe(960 / 1.25);
      expect(await clippedIn(page, '.live-panel')).toEqual([]);
      await evidence(page, info, `${layout}-controls`);

      const button = (key) => live.getByRole('button', { name: t(key), exact: true });
      const before = await picture.getAttribute('src');
      await button('web_down').click();
      await scrolledTo('/', 85);
      await expect(picture).not.toHaveAttribute('src', before);
      await evidence(page, info, `${layout}-down`);
      await button('web_up').click();
      await expect.poll(() => places('/').at(-1)[0]).toBe(0);
      await picture.hover();
      await page.mouse.wheel(0, 300);
      await page.mouse.wheel(0, 300);
      await scrolledTo('/', 60);
      await button('web_top').click();
      await expect.poll(() => places('/').at(-1)[0]).toBe(0);

      // A click lands where it is made, and the console keeps its keys.
      const box = await picture.boundingBox();
      const click = (y) => page.mouse.click(box.x + box.width / 2, box.y + box.height * y);
      await click(0.2);
      await expect.poll(() => places('/program').length).toBeGreaterThan(0);
      expect(await page.evaluate(() => document.activeElement.tagName)).not.toBe('IMG');
      let homes = requests.filter((r) => r === '/').length;
      await button('web_home').click();
      await expect.poll(() => requests.filter((r) => r === '/').length).toBe(homes + 1);
      await expect.poll(() => places('/').at(-1)[0]).toBe(0);
      await button('web_zoom_in').click();
      await expect(live.locator('.web-percent')).toHaveText('150%');
      await expect.poll(() => places('/').at(-1)[1]).toBeLessThan(700);
      // A new window opens in this one.
      const programs = places('/program').length;
      await click(0.5);
      await expect.poll(() => places('/program').length).toBeGreaterThan(programs);
      const back = places('/').length;
      await button('web_back').click();
      await expect.poll(() => places('/').length).toBeGreaterThan(back);
      // Not to ourselves: it stays where it is.
      await click(0.8);
      await expect.poll(() => requests.includes('/own')).toBe(true);
      await page.waitForTimeout(500);
      await expect(live.locator('.web-percent')).toHaveText('150%');
      await evidence(page, info, `${layout}-zoomed`);

      // Black closes it at once; it comes back as large as it was, and where it was.
      await click(0.2);
      await expect.poll(() => places('/program').at(-1)[1]).toBeLessThan(700);
      await button('web_down').click();
      await scrolledTo('/program', 85);
      await page.waitForTimeout(400);
      homes = requests.filter((r) => r === '/').length;
      const seen = places('/program').length;
      await api.mask('black');
      await expect(picture).toHaveCount(0);
      await expect(button('web_down')).toBeDisabled();
      await api.mask('normal');
      await expect(picture).toBeVisible({ timeout: 20_000 });
      await expect(live.locator('.web-percent')).toHaveText('150%');
      await expect.poll(() => places('/program').length).toBeGreaterThan(seen);
      await scrolledTo('/program', 85);
      // (One is the server's own look before it goes live; the window doesn't open it.)
      expect(requests.filter((r) => r === '/').length - homes).toBeLessThanOrEqual(1);
      await button('web_home').click();
      await expect.poll(() => requests.filter((r) => r === '/').length).toBeGreaterThan(homes);
    });

    test('in the slides it can only be zoomed; one button gives it a window', async ({ page, api, context, lang, t }, info) => {
      await openConsole(page, lang);
      const display = await context.newPage();
      await display.goto('/display');
      await api.post('/api/service/add', await makeItem(api, { zoom: 200 }));
      await api.goLive(0);
      // Laid out for half the width, and filling the screen.
      const { width } = display.viewportSize();
      await expect.poll(() => places('/').at(-1)?.[1]).toBe(width / 2);
      expect((await display.locator('iframe.web-page').boundingBox()).width).toBeCloseTo(width, 0);
      await evidence(display, info, `${layout}-slides-200`);
      const live = page.locator('.live-panel');
      await expect(live.locator('.web-locked')).toContainText(t('web_locked'));
      await expect(live.locator('.web-picture')).toHaveCount(0);
      expect(await clippedIn(page, '.live-panel')).toEqual([]);
      await evidence(page, info, `${layout}-slides`);
      await live.getByRole('button', { name: t('web_in_window'), exact: true }).click();
      await expect(live.locator('.web-picture')).toBeVisible({ timeout: 20_000 });
      await expect(live.locator('.web-percent')).toHaveText('200%');
      expect((await api.state()).service[0].web).toEqual({ url: `${site}/`, window: true, zoom: 200 });
    });
  });
}

for (const layout of ['classic', 'show']) {
  test.describe(`Preview, ${layout}`, () => {
    test.use({ layout });

    test('the page itself is in Preview, and goes live where it was brought there', async ({ page, api, context, lang, t }, info) => {
      await openConsole(page, lang);
      if (layout === 'show') await page.locator('.show-preview-btn').click();
      const item = await makeItem(api, { window: true });
      await api.post('/api/service/add', item);
      await api.post('/api/preview', { item, slide_index: 0 });
      const preview = page.locator(layout === 'show' ? '.show-preview' : '.deck-panel:not(.live-panel)');
      const live = page.locator('.live-panel');
      const picture = preview.locator('.web-picture');
      await expect(picture).toBeVisible({ timeout: 20_000 });
      await expect(preview.locator('.web-caption')).toHaveText(t('web_scroll_preview'));
      await expect(live.locator('.web-picture')).toHaveCount(0);
      await evidence(page, info, `${layout}-in-preview`);
      const button = (panel, key) => panel.getByRole('button', { name: t(key), exact: true });
      await button(preview, 'web_zoom_in').click();
      await expect(preview.locator('.web-percent')).toHaveText('125%');
      const box = await picture.boundingBox();
      await page.mouse.click(box.x + box.width / 2, box.y + box.height * 0.2);
      await expect.poll(() => places('/program').length).toBeGreaterThan(0);
      await button(preview, 'web_down').click();
      await scrolledTo('/program', 85);
      await page.waitForTimeout(500);
      // Nothing of it was on the projector.
      expect((await api.state()).web).toBeUndefined();

      const seen = places('/program').length;
      await preview.locator(`button[title^="${t('send_live')}"]`).click();
      await expect(live.locator('.web-picture')).toBeVisible({ timeout: 20_000 });
      await expect(live.locator('.web-percent')).toHaveText('125%');
      await expect.poll(() => places('/program').length).toBeGreaterThan(seen);
      await scrolledTo('/program', 85);
      // Both at once; a click goes only where it was made.
      await expect(picture).toBeVisible();
      await page.waitForTimeout(1500);
      await evidence(page, info, `${layout}-preview-and-live`);
      for (const panel of [preview, live]) await expect(panel.locator('.web-caption')).toBeInViewport({ ratio: 1 });
      expect(await clippedIn(page, layout === 'show' ? '.show-preview' : '.deck-panel:not(.live-panel)')).toEqual([]);
      expect(await clippedIn(page, '.live-panel')).toEqual([]);
      const acts = [];
      page.on('request', (r) => r.url().endsWith('/api/web/act') && r.postDataJSON().do !== 'look' && acts.push(r.postDataJSON()));
      await button(preview, 'web_top').click();
      await button(live, 'web_up').click();
      await expect.poll(() => acts.map((a) => `${a.of} ${a.do}`)).toEqual(['preview top', 'live up']);
      expect(requests).not.toContain('/own');

      // Another item in Preview: its page is gone from there, not from the projector.
      await api.post('/api/preview', { item: { ...item, id: 'other', kind: 'custom', web: null }, slide_index: 0 });
      await expect(picture).toHaveCount(0);
      await expect(live.locator('.web-picture')).toBeVisible();
      // One for the slides is shown in the same way.
      await api.post('/api/preview', { item: await makeItem(api, {}), slide_index: 0 });
      await expect(picture).toBeVisible({ timeout: 20_000 });
      await button(preview, 'web_down').click();
      await scrolledTo('/', 85);
    });

    test('without a browser that answers Preview has the title and address', async ({ page, api, lang }, info) => {
      const broken = path.join(dataDir(), '..', 'broken.sh');
      fs.writeFileSync(broken, '#!/bin/sh\nexit 1\n', { mode: 0o755 });
      fs.writeFileSync(real(), broken);
      await openConsole(page, lang);
      if (layout === 'show') await page.locator('.show-preview-btn').click();
      await api.post('/api/preview', { item: await makeItem(api, {}), slide_index: 0 });
      await api.waitState((s) => s.web_preview?.state === 'failed', 'the end of it');
      const preview = page.locator(layout === 'show' ? '.show-preview' : '.deck-panel:not(.live-panel)');
      await expect(preview).toContainText('Дарения');
      await expect(preview.locator('.web-picture, .web-controls')).toHaveCount(0);
      await evidence(page, info, `${layout}-preview-failed`);
    });
  });
}

test('the phone goes up, down and back; the zoom is chosen in the dialog', async ({ page, api, context, lang, t }, info) => {
  await api.post('/api/service/add', await makeItem(api, { window: true }));
  await openConsole(page, lang);
  await page.locator('.service-item-row').first().click({ button: 'right' });
  await page.getByRole('menuitem', { name: `${t('web_edit')}…`, exact: true }).click();
  const d = page.locator('.web-dialog');
  await expect(d.locator('.web-save')).toBeEnabled();
  await d.getByRole('button', { name: '150%', exact: true }).click();
  expect(await clippedIn(page, '.web-dialog')).toEqual([]);
  await evidence(page, info, 'dialog-zoom');
  await d.locator('.web-save').click();
  await api.waitState((s) => s.service[0].web.zoom === 150, 'the zoom');

  const phone = await context.newPage();
  await phone.setViewportSize({ width: 360, height: 740 });
  await phone.goto('/remote');
  await expect(phone.locator('.web-controls')).toHaveCount(0);
  await api.goLive(0);
  await expect(phone.locator('.web-controls')).toBeVisible({ timeout: 20_000 });
  expect(await clippedIn(phone, '.web-controls')).toEqual([]);
  await evidence(phone, info, 'phone');
  await phone.getByRole('button', { name: t('web_down'), exact: true }).click();
  await scrolledTo('/', 85);
  await phone.getByRole('button', { name: t('web_up'), exact: true }).click();
  await expect.poll(() => places('/').at(-1)[0]).toBe(0);
});
