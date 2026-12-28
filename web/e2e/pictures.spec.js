// Slow pictures (an old laptop scaling a new theme's photo) never hold up the service.
import { test, expect, openConsole } from './helpers.js';

test.use({ layout: 'show' });

test('Show asks for two pictures at a time, and the projector keeps the last background', async ({ page, api, lang, context }) => {
  const songs = ['Amazing Grace', 'Велик е Бог', 'Хвала с акорди', 'Песен 01', 'Песен 02', 'Песен 03', 'Песен 04'];
  const st = await api.addSongs(...songs);
  // Seven themes with pictures of their own, as the server would say.
  let now = 0;
  let most = 0;
  let hold = 0;
  let missing = '/slow-bg/6';
  // The first time only: drawing a loaded picture takes it from the browser's cache, which is off
  // while requests are answered here.
  const seen = new Set();
  const png = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64');
  await context.route(/\/slow-bg\//, async (route) => {
    const url = route.request().url();
    const console = route.request().frame().page() === page && !seen.has(url);
    if (console) seen.add(url);
    if (console) most = Math.max(most, ++now);
    await new Promise((r) => setTimeout(r, hold));
    if (missing && url.includes(missing)) return route.fulfill({ status: 404, body: '' });
    if (console) now -= 1;
    await route.fulfill({ contentType: 'image/png', headers: { 'cache-control': 'public, max-age=86400' }, body: png });
  });
  const theme = (i) => ({ name: `T${i}`, background_type: 'image', background_color: '#102030', bg_url: `/slow-bg/${i}` });
  await context.route('**/api/themes', async (route) => route.fulfill({ json: songs.map((_, i) => theme(i)) }));
  await context.route(/\/api\/themes\/T\d$/, (route) => route.fulfill({ json: theme(Number(route.request().url().at(-1))) }));
  // (The live theme comes with the state.)
  await context.routeWebSocket(/\/ws/, (ws) => {
    const server = ws.connectToServer();
    server.onMessage((m) => {
      const s = JSON.parse(m);
      if (s.service) {
        s.service.forEach((it, i) => (it.theme_name = `T${i}`));
        const row = s.active_service_index;
        if (s.layers.slide.item) s.live_theme = { ...(s.live_theme ?? {}), ...theme(row) };
        s.next_background = `/slow-bg/${row === null ? 0 : row + 1}`;
        if (s.settings) s.settings.theme_level = 'song';
      }
      ws.send(JSON.stringify(s));
    });
  });
  expect(st.service.length).toBe(7);

  const projector = await context.newPage();
  await projector.goto('/display');
  await api.goLive(0);
  const shown = () => projector.locator('.bg-layer').last().evaluate((el) => (el.style.backgroundImage.includes('url') ? el.style.backgroundImage : getComputedStyle(el).backgroundColor));
  await expect.poll(shown).toContain('/slow-bg/0');
  // The next one was loaded ahead.
  hold = 1500;
  await expect.poll(shown).toContain('/slow-bg/0');
  await api.goLive(1);
  await expect.poll(shown, { timeout: 700 }).toContain('/slow-bg/1');
  // Another one wasn't: the last background stays until it is there.
  await api.goLive(5);
  await projector.waitForTimeout(400);
  expect(await shown()).toContain('/slow-bg/1');
  await expect.poll(shown).toContain('/slow-bg/5');

  // Under Black it is gone for good: Show brings the next song's colour, never the last picture.
  await api.patchSettings({ unblank_on_live: false });
  await api.mask('black');
  await expect(projector.locator('.black-mask.active')).toHaveCount(1);
  await api.goLive(3);
  await api.mask('normal');
  await expect.poll(shown, { timeout: 700 }).toBe('rgb(16, 32, 48)');
  await expect.poll(shown).toContain('/slow-bg/3');
  // One that can't be loaded: the theme's colour, not black.
  await api.goLive(6);
  await expect.poll(shown).toBe('rgb(16, 32, 48)');
  missing = '';

  most = 0;
  await openConsole(page, lang);
  await expect(page.locator('.show-block')).toHaveCount(7);
  await page.locator('.show-block[data-row="1"] .show-item-head .icon-btn').click();
  await api.waitState((s) => s.active_service_index === 1, 'live at once', 1000);
  await expect.poll(() => page.locator('.show-block[data-row="6"] .sg-grid, .show-block[data-row="6"] [style*="--sg-bg"]').first().getAttribute('style'), { timeout: 15000 }).toContain('/slow-bg/6');
  expect(most, 'the other connections are for the buttons').toBe(2);
});
