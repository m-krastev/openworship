// The bars between the console's columns: dragged, from the keyboard, remembered, back to the usual
// width; however far they are pulled every toolbar stays whole.
import { test, expect, chooseLayout, clippedIn, evidence, openConsole } from './helpers.js';

const PANELS = '.menubar, .panel, .show-side, .show-mid, .show-left, .deck-toolbar, .lib-toolbar';
const width = async (page, sel) => Math.round((await page.locator(sel).first().boundingBox()).width);
async function drag(page, column, dx) {
  const b = await page.locator(`[data-column="${column}"]`).boundingBox();
  await page.mouse.move(b.x + 4, b.y + b.height / 3);
  await page.mouse.down();
  await page.mouse.move(b.x + 4 + dx / 2, b.y + b.height / 3);
  await page.mouse.move(b.x + 4 + dx, b.y + b.height / 3);
  await page.mouse.up();
  await page.waitForTimeout(100);
}
const whole = async (page) => {
  expect(await clippedIn(page, PANELS)).toEqual([]);
  // No column pushed out of the window, no toolbar wider than its panel.
  expect(await page.evaluate(() => [document.documentElement, document.querySelector('.workspace'), ...document.querySelectorAll('.deck-toolbar, .lib-toolbar')].filter((el) => el.scrollWidth > el.clientWidth + 1).map((el) => el.className))).toEqual([]);
};

test('Classic: columns by dragging and by keys, remembered, back with a double click', async ({ page, api, lang }, ti) => {
  await api.addSongs('Amazing Grace', 'Велик е Бог');
  await api.goLive(1);
  await openConsole(page, lang);
  const start = { library: await width(page, '.library-panel') };
  await drag(page, 'classic_library', -32);
  expect(await width(page, '.library-panel')).toBe(start.library - 32);
  const preview = await width(page, '.deck-panel');
  await drag(page, 'classic_preview', -30);
  expect(Math.abs((await width(page, '.deck-panel')) - (preview - 30))).toBeLessThanOrEqual(1);
  await page.reload();
  await expect(page.locator('.menubar[data-connected="true"]')).toHaveCount(1);
  expect(await width(page, '.library-panel')).toBe(start.library - 32);
  await page.locator('[data-column="classic_library"]').dblclick();
  await expect.poll(() => width(page, '.library-panel')).toBe(start.library);

  // The arrow keys move the bar, not Live.
  const before = (await api.state()).layers.slide.slide_index;
  await page.locator('[data-column="classic_library"]').press('ArrowLeft');
  await expect.poll(() => width(page, '.library-panel')).toBe(start.library - 16);
  expect((await api.state()).layers.slide.slide_index).toBe(before);

  // As far as each goes, with the seconds of the loop in the toolbar too.
  await page.locator('.live-panel .loop-btn').click();
  await expect(page.locator('.live-panel .loop-sel')).toBeVisible();
  await page.locator('[data-column="classic_library"]').dblclick();
  await page.locator('[data-column="classic_preview"]').dblclick();
  await page.waitForTimeout(100);
  await whole(page);
  await evidence(page, ti, 'columns-loop');
  for (const [column, dx] of [['classic_library', 900], ['classic_service', -900], ['classic_preview', 900], ['classic_preview', -900], ['classic_library', -900], ['classic_service', 900]]) {
    await drag(page, column, dx);
    await whole(page);
    // The search takes what its panel gives: the star stays at the right end.
    const [star, panel] = [await page.locator('.fav-filter').boundingBox(), await page.locator('.library-panel').boundingBox()];
    expect(panel.x + panel.width - star.x - star.width).toBeLessThan(12);
    await evidence(page, ti, `columns-${column}${dx}`);
  }
});

test('Show: both sides change their width, and stay whole', async ({ page, api, lang }, ti) => {
  await api.addSongs('Amazing Grace', 'Велик е Бог');
  await api.goLive(1);
  await openConsole(page, lang);
  await chooseLayout(page, 'show');
  const left = await width(page, '.show-left');
  await drag(page, 'show_left', 60);
  expect(await width(page, '.show-left')).toBe(left + 60);
  await page.locator('.show-left .library-panel .compact-row').first().dblclick();
  await expect(page.locator('.show-preview .sg-card').first()).toBeVisible();
  for (const [column, dx] of [['show_left', 900], ['show_live', -900], ['show_left', -900], ['show_live', 900]]) {
    await drag(page, column, dx);
    await whole(page);
    await evidence(page, ti, `columns-${column}${dx}`);
  }
});

test('the menu bar shows a broken link only while the program is not there', async ({ page, api, lang, t }) => {
  let drop;
  await page.routeWebSocket(/\/ws/, (ws) => {
    if (drop === true) return ws.close();
    ws.connectToServer();
    drop = () => ws.close();
  });
  await openConsole(page, lang);
  await expect(page.locator('.link-lost')).toHaveCount(0);
  await expect(page.locator('.menu-right')).toHaveText('');
  const close = drop;
  drop = true;
  await close();
  await expect(page.locator('.link-lost')).toHaveAttribute('title', t('reconnecting'));
});
