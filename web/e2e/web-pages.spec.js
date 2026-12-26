// Web pages as service items: added with their address, on the projector inside the slides or, for
// a site that doesn't allow that, in a browser window of their own (here a stand-in program,
// e2e/server.mjs), and never there when they aren't live.
import { test, expect, openConsole, clippedIn, dataDir, evidence } from './helpers.js';
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';

const html = (title, body) => `<!doctype html><meta charset="utf-8"><title>${title}</title><body style="margin:0;font:7vw sans-serif;background:#fdf6e3;color:#333"><h1 style="font-size:9vw">${title}</h1>${body}`;
const PAGES = {
  '/': html('Дарения за сиропиталището', '<p id="size"></p><script>size.textContent = innerWidth + "x" + innerHeight; setInterval(() => fetch("/alive"), 100)</script>'),
  '/bank': html('Банка', 'Само в прозорец'),
  // Does everything a page may not do to the projector.
  '/rude': html('Груба страница', `<p id="did">чака</p><script>
    const did = [];
    const tryIt = async (what, f) => { try { const r = await f(); did.push(what + ':' + (r === null ? 'null' : 'ok')); } catch { did.push(what + ':no'); } };
    (async () => {
      await tryIt('top', () => { top.location = '/bank'; });
      await tryIt('open', () => window.open('/bank'));
      await tryIt('parent', () => parent.document.title);
      await tryIt('camera', () => navigator.mediaDevices.getUserMedia({ video: true }));
      await tryIt('place', () => new Promise((r, no) => navigator.geolocation.getCurrentPosition(r, no)));
      document.getElementById('did').textContent = did.join(' ') + ' done';
    })();
  </script>`)
};

let server;
let site;
let requests;
test.beforeEach(async () => {
  requests = [];
  server = http.createServer(async (req, res) => {
    requests.push({ url: req.url, agent: req.headers['user-agent'], referer: req.headers.referer });
    // Goes on to another page by itself, after the server's look at it.
    const next = req.url.startsWith('/to?') && html('Напред', `<script>location = ${JSON.stringify(req.url.slice(4))}</script>`);
    if (req.url === '/slow') await new Promise((r) => setTimeout(r, 1500));
    const body = next || PAGES[req.url];
    const headers = { 'Content-Type': 'text/html; charset=utf-8', ...(req.url === '/bank' ? { 'X-Frame-Options': 'SAMEORIGIN' } : {}) };
    res.writeHead(body ? 200 : 404, headers).end(body ?? 'none');
  });
  await new Promise((r) => server.listen(0, '127.0.0.1', r));
  site = `http://127.0.0.1:${server.address().port}`;
});
test.afterEach(() => {
  server.closeAllConnections();
  server.close();
});

/** The browser windows opened for a page so far: { pid, args }. */
function windows() {
  const log = path.join(dataDir(), '..', 'browser.log');
  if (!fs.existsSync(log)) return [];
  return fs.readFileSync(log, 'utf8').trim().split('\n').filter((l) => l.includes(site)).map((l) => ({ pid: Number(l.split(' ')[0]), args: l.slice(l.indexOf(' ') + 1) }));
}
const alive = ({ pid }) => {
  try {
    return process.kill(pid, 0);
  } catch {
    return false;
  }
};
const openNow = () => windows().filter(alive).length;

const dialog = (page) => page.locator('.web-dialog');
async function openDialog(page, t) {
  await page.locator('.library-panel').getByTitle(t('custom_slides'), { exact: true }).click();
  await page.locator('.web-page-new').click();
  await expect(dialog(page)).toBeVisible();
}
const way = (page, t, key) => dialog(page).getByRole('button', { name: t(key), exact: true });
const notice = (page) => page.locator('.live-panel .web-notice');
const makeItem = (api, url, window = false, title = '') => api.post('/api/web/item', { url, window, title });

async function openDisplay(context) {
  const display = await context.newPage();
  await display.goto('/display');
  await expect(display.locator('.display-fullscreen')).toBeVisible();
  return display;
}

for (const layout of ['classic', 'show']) {
  test.describe(layout, () => {
    test.use({ layout });

    test('a page is added by its address and is on the projector only while it is live', async ({ page, api, context, lang, t }, info) => {
      await openConsole(page, lang);
      await openDialog(page, t);
      const d = dialog(page);
      await expect(d.getByRole('button', { name: t('add_to_service'), exact: true })).toBeDisabled();
      await evidence(page, info, `${layout}-dialog-new`);
      await d.locator('input').first().fill(site);
      await page.keyboard.press('Enter');
      await expect(d.locator('.web-says .ok')).toHaveText(t('web_found_embeds'));
      await expect(d.locator('input').nth(1)).toHaveValue('Дарения за сиропиталището');
      await expect(way(page, t, 'web_way_slides')).toHaveAttribute('aria-pressed', 'true');
      expect(await clippedIn(page, '.web-dialog')).toEqual([]);
      await evidence(page, info, `${layout}-dialog`);
      await d.locator('.web-add').click();
      await expect(d).toHaveCount(0);
      const st = await api.waitState((s) => s.service.length === 1, 'the item');
      expect(st.service[0]).toMatchObject({ kind: 'web', title: 'Дарения за сиропиталището', web: { url: `${site}/`, window: false } });

      const display = await openDisplay(context);
      const frame = display.locator('iframe.web-page');
      await api.goLive(0);
      await expect(frame).toHaveClass(/loaded/);
      await expect(display.frameLocator('iframe.web-page').locator('h1')).toHaveText('Дарения за сиропиталището');
      // Laid out for the screen's own pixels, and filling it.
      const { width } = display.viewportSize();
      await expect(display.frameLocator('iframe.web-page').locator('#size')).toHaveText(`${width}x${(width * 9) / 16}`);
      await expect(display.locator('.main-text')).toHaveCount(0);
      // An alert is seen over it.
      await api.post('/api/alerts/show', { text: 'Кола СТ 1234 АВ' });
      await expect(display.locator('.prop-alert')).toBeVisible();
      await evidence(display, info, `${layout}-projector`);
      await api.post('/api/alerts/show', { text: null });
      // The console has its name and address, never a second copy of it.
      await expect(page.locator('.live-monitor .web-stand-in')).toContainText('Дарения за сиропиталището');
      await expect(page.locator('iframe')).toHaveCount(0);
      await expect(notice(page)).toHaveCount(0);
      await evidence(page, info, `${layout}-live`);
      expect(await clippedIn(page, '.live-panel')).toEqual([]);

      for (const mask of ['black', 'theme', 'desktop', 'clear_text']) {
        await api.mask(mask);
        await expect(frame, mask).toHaveCount(0);
        await api.mask('normal');
        await expect(frame, mask).toHaveClass(/loaded/);
      }
      await api.post('/api/layers/clear/all');
      await expect(frame).toHaveCount(0);
      // It doesn't run on out of sight.
      await display.waitForTimeout(300);
      const before = requests.length;
      await display.waitForTimeout(500);
      expect(requests.length).toBe(before);
      expect(requests.filter((r) => r.referer && !/^http:\/\/127\.0\.0\.1:\d+\/$/.test(r.referer) && r.url !== '/alive')).toEqual([]);
    });

    test('a site that refuses gets a window of its own, closed with the item', async ({ page, api, context, lang, t }, info) => {
      await openConsole(page, lang);
      await openDialog(page, t);
      const d = dialog(page);
      await d.locator('input').first().fill(`${site.replace('http://', '')}/bank`);
      await d.locator('.web-check').click();
      await expect(d.locator('.web-says .ok')).toHaveText(t('web_found_window'));
      await expect(way(page, t, 'web_way_window')).toHaveAttribute('aria-pressed', 'true');
      await evidence(page, info, `${layout}-dialog-window`);
      // The operator may insist.
      await way(page, t, 'web_way_slides').click();
      await expect(d.locator('.hint')).toHaveText(t('web_way_slides_refused'));
      await d.locator('.web-preview').click();
      await expect(d).toHaveCount(0);
      await expect(page.locator('.web-stand-in, .sg-face.media').first()).toBeVisible();
      await evidence(page, info, `${layout}-preview`);
      const display = await openDisplay(context);
      await api.post('/api/live/from-preview');
      await expect(notice(page)).toContainText(t('web_why_refuses'));
      await expect(display.locator('iframe')).toHaveCount(0);
      await expect(display.locator('.main-text')).toHaveCount(0);
      expect(await clippedIn(page, '.live-panel')).toEqual([]);
      await evidence(page, info, `${layout}-refused`);
      expect(windows()).toEqual([]);
      if (layout === 'show') await expect(page.locator('.deck-badge')).toHaveText(t('web_off'));

      await notice(page).getByRole('button', { name: t('web_in_window'), exact: true }).click();
      await expect.poll(openNow).toBe(1);
      expect(windows()[0].args).toMatch(new RegExp(`^--app=${site}/bank `));
      await expect(notice(page)).toHaveCount(0);
      await expect(page.locator('.live-monitor .web-stand-in')).toBeVisible();
      if (layout === 'show') await expect(page.locator('.deck-badge')).toHaveText(t('show_item_live'));
      await expect(display.locator('iframe')).toHaveCount(0);

      // Closed with Black, with another item, with Clear All, and when the console is gone.
      await page.goto('/stage');
      await api.mask('black');
      await expect.poll(openNow).toBe(0);
      await api.mask('normal');
      await expect.poll(openNow).toBe(1);
      await api.addSongs('Amazing Grace');
      await api.goLive(0);
      await expect.poll(openNow).toBe(0);
      await api.post('/api/live/undo');
      await expect.poll(openNow).toBe(1);
      await api.post('/api/layers/clear/all');
      await expect.poll(openNow).toBe(0);
    });
  });
}

test('quick changes never leave a window behind, and one closed by hand is said', async ({ page, api, lang, t }, info) => {
  await openConsole(page, lang);
  const bank = await makeItem(api, `${site}/bank`, true);
  await api.post('/api/service/add', bank);
  await api.addSongs('Amazing Grace');
  for (let i = 0; i < 8; i++) {
    await api.goLive(0);
    if (i % 2) await page.waitForTimeout(60 * i);
    await api.goLive(1);
  }
  await page.waitForTimeout(800);
  expect(openNow()).toBe(0);
  await api.goLive(0);
  await expect.poll(openNow).toBe(1);
  process.kill(windows().find(alive).pid);
  await expect(notice(page)).toContainText(t('web_why_closed'));
  expect(openNow()).toBe(0);
  await evidence(page, info, 'closed');
  await notice(page).getByRole('button', { name: t('web_open_again'), exact: true }).click();
  await expect.poll(openNow).toBe(1);
  await expect(notice(page)).toHaveCount(0);
  await api.post('/api/service/clear');
  await api.mask('theme');
  await expect.poll(openNow).toBe(0);
});

test('a page that does not answer leaves the background on the projector, and the operator knows', async ({ page, api, context, lang, t }, info) => {
  await openConsole(page, lang);
  const item = await makeItem(api, `${site}/`, false, 'Дарения');
  server.closeAllConnections();
  await new Promise((r) => server.close(r));
  const display = await openDisplay(context);
  await api.post('/api/live', { item, slide_index: 0 });
  await expect(notice(page)).toContainText(t('web_why_offline'));
  await expect(display.locator('iframe')).toHaveCount(0);
  await expect(page.locator('.live-monitor .web-stand-in')).toHaveCount(0);
  await evidence(page, info, 'offline');
  const port = Number(new URL(site).port);
  await new Promise((r) => server.listen(port, '127.0.0.1', r));
  await notice(page).getByRole('button', { name: t('web_retry'), exact: true }).click();
  await expect(display.locator('iframe.web-page')).toHaveClass(/loaded/);
  await expect(notice(page)).toHaveCount(0);
});

test('a page cannot leave its frame, open windows or use the camera', async ({ api, context }) => {
  const display = await openDisplay(context);
  await context.grantPermissions(['camera', 'geolocation']);
  await api.post('/api/live', { item: await makeItem(api, `${site}/rude`), slide_index: 0 });
  const did = display.frameLocator('iframe.web-page').locator('#did');
  await expect(did).toHaveText(/done$/);
  expect(await did.textContent()).toMatch(/^top:(no|ok) open:null parent:no camera:no place:no done$/);
  await expect(display).toHaveURL(/\/display$/);
  expect(context.pages()).not.toContainEqual(expect.objectContaining({ url: `${site}/bank` }));
  // Nor can the mouse or the keyboard get into it.
  await display.mouse.click(300, 300);
  expect(await display.evaluate(() => document.activeElement.tagName)).toBe('BODY');
});

test('a page cannot bring OpenWorship itself into its frame', async ({ api, context, baseURL }) => {
  // (With an address of its own on the projector page, the console in the frame could do anything.)
  const refused = [];
  const display = await openDisplay(context);
  display.on('console', (m) => m.text().includes('frame-ancestors') && refused.push(m.text()));
  for (const own of ['/control', '/display', '/lyrics']) {
    refused.length = 0;
    await api.post('/api/live', { item: await makeItem(api, `${site}/to?${baseURL}${own}`), slide_index: 0 });
    await expect.poll(() => refused.length, own).toBeGreaterThan(0);
    await expect(display.frameLocator('iframe.web-page').locator('.control-shell, .display-fullscreen')).toHaveCount(0);
  }
});

test('the dialog: one item however quickly it is pressed, another address at any time, errors in words', async ({ page, api, lang, t }) => {
  await openConsole(page, lang);
  await openDialog(page, t);
  const d = dialog(page);
  // While one address is looked at, another can be.
  await d.locator('input').first().fill(`${site}/slow`);
  await d.locator('.web-check').click();
  await expect(d.locator('.web-check')).toBeDisabled();
  await d.locator('input').first().fill(`${site}/`);
  await d.locator('.web-check').click();
  await expect(d.locator('.web-says .ok')).toHaveText(t('web_found_embeds'));
  await page.waitForTimeout(1700);
  await expect(d.locator('.web-says .ok')).toHaveText(t('web_found_embeds'));
  await expect(d.locator('input').first()).toHaveValue(`${site}/`);
  // The server can't be reached.
  await page.route('**/api/web/item', (r) => r.abort());
  await d.locator('.web-add').click();
  await expect(d.locator('.web-says .warn')).toHaveText(new RegExp(`^${t('error_msg').replace('{msg}', '.+')}$`));
  await page.unroute('**/api/web/item');
  await page.route('**/api/web/item', async (r) => {
    await new Promise((ok) => setTimeout(ok, 300));
    await r.continue();
  });
  await d.locator('.web-add').dblclick();
  await expect(d).toHaveCount(0);
  await page.waitForTimeout(500);
  expect((await api.state()).service.length).toBe(1);
});

test('the stage, the stream and the phone get the name and address, not the page', async ({ page, api }, info) => {
  await api.post('/api/service/add', await makeItem(api, `${site}/`, false, 'Дарения'));
  await api.goLive(0);
  await api.waitState((s) => s.web?.state === 'shown', 'the page');
  const seen = requests.length;
  await page.goto('/stage');
  await expect(page.locator('.current-box')).toContainText('Дарения');
  await expect(page.locator('.current-box')).toContainText(site);
  await evidence(page, info, 'stage');
  await page.goto('/obs');
  await expect(page.getByText('Дарения')).toHaveCount(0);
  await page.goto('/remote');
  await expect(page.locator('.web-stand-in')).toContainText('Дарения');
  await evidence(page, info, 'remote');
  await expect(page.locator('iframe')).toHaveCount(0);
  await api.put('/api/outputs/lobby', { id: 'lobby', name: 'Lobby' });
  await page.goto('/display/lobby');
  await expect(page.locator('.stage-1080p')).toBeVisible();
  await expect(page.locator('iframe')).toHaveCount(0);
  await expect(page.locator('.main-text')).toHaveCount(0);
  await api.del('/api/outputs/lobby');
  await page.waitForTimeout(500);
  await expect(page.locator('iframe')).toHaveCount(0);
  expect(requests.slice(seen), 'only the server looked at it').toEqual([]);
});

test('an item is edited from the service, undone, and survives saving and opening', async ({ page, api, lang, t, request }, info) => {
  await api.post('/api/service/add', await makeItem(api, `${site}/`, false, 'Дарения'));
  await openConsole(page, lang);
  const row = page.locator('.service-item-row').filter({ hasText: 'Дарения' }).first();
  await row.click({ button: 'right' });
  await evidence(page, info, 'menu');
  await page.getByRole('menuitem', { name: `${t('web_edit')}…`, exact: true }).click();
  const d = dialog(page);
  await expect(d.locator('.web-says .ok')).toBeVisible();
  await expect(d.locator('input').nth(1)).toHaveValue('Дарения');
  await d.locator('input').nth(1).fill('Дарения за децата');
  await way(page, t, 'web_way_window').click();
  await evidence(page, info, 'edit');
  await d.locator('.web-save').click();
  await expect(d).toHaveCount(0);
  let st = await api.waitState((s) => s.service[0].title === 'Дарения за децата', 'the change');
  expect(st.service[0].web).toEqual({ url: `${site}/`, window: true });
  expect(st.service_undo).toEqual({ what: 'edit', title: 'Дарения за децата' });

  const osz = await (await request.get('/api/service/export.osz')).body();
  await api.post('/api/service/undo');
  await api.waitState((s) => s.service[0].title === 'Дарения', 'undo');
  await request.post('/api/service/import-osz', { data: osz, headers: { 'Content-Type': 'application/octet-stream' } });
  st = await api.waitState((s) => s.service[0]?.title === 'Дарения за децата', 'the opened service');
  expect(st.service[0]).toMatchObject({ kind: 'web', web: { url: `${site}/`, window: true } });
});

test('an address that can never work is not added', async ({ page, lang, t, baseURL }) => {
  await openConsole(page, lang);
  await openDialog(page, t);
  const d = dialog(page);
  for (const [url, why] of [['file:///etc/passwd', 'web_why_address'], [`${baseURL}/control`, 'web_why_own']]) {
    await d.locator('input').first().fill(url);
    await page.keyboard.press('Enter');
    await expect(d.locator('.web-says .warn')).toHaveText(t(why));
    await expect(d.locator('.web-add')).toBeDisabled();
  }
  // The console's keys don't reach Live from here, and Escape closes it.
  await page.keyboard.press('Escape');
  await expect(d).toHaveCount(0);
});
