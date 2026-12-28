// The console's two layouts at 1280x800 (the ThinkPad X200s) and 1920x1080, in English and
// Bulgarian: nothing cut off, every menu inside the window, and screenshots of the key screens.
import { test, expect, openConsole, chooseLayout, clippedIn, evidence, openMenu } from './helpers.js';

async function loadService(api) {
  await api.addSongs('Amazing Grace', 'Велик е Бог', 'Хвала с акорди');
  await api.goLive(1, 1);
  await api.post('/api/preview', { item: await api.songByTitle('Amazing Grace'), slide_index: 0 }).catch(() => {});
}

/** Everything on screen that can cut text off: panels' buttons, tabs, toolbars, headings. */
const PANELS = '.menubar, .panel, .show-side, .show-mid, .show-left, .section-bar, .deck-toolbar, .lib-toolbar';

test.describe('console layout', () => {
  test('Classic: nothing cut off, screenshot', async ({ page, api, lang }, ti) => {
    await loadService(api);
    await openConsole(page, lang);
    await expect(page.locator('.live-panel .slide-card.selected')).toHaveCount(1);
    expect(await clippedIn(page, PANELS)).toEqual([]);
    // Every toolbar button is inside its toolbar.
    const outside = await page.evaluate(() => {
      const bad = [];
      for (const tb of document.querySelectorAll('.deck-toolbar, .lib-toolbar, .deck-head')) {
        if (!tb.offsetParent) continue;
        const box = tb.getBoundingClientRect();
        for (const b of tb.querySelectorAll('button, select')) {
          const r = b.getBoundingClientRect();
          if (b.offsetParent && r.width && (r.right > box.right + 1 || r.left < box.left - 1)) bad.push(b.title || b.textContent.trim());
        }
      }
      return bad;
    });
    expect(outside).toEqual([]);
    await evidence(page, ti, 'classic');
    await expect(page).toHaveScreenshot('classic.png');
  });

  test('Show: nothing cut off, preview area, screenshot', async ({ page, api, lang }, ti) => {
    await loadService(api);
    await openConsole(page, lang);
    await chooseLayout(page, 'show');
    await expect(page.locator('.show-block.live-block .sg-card.selected')).toHaveCount(1);
    // The service is above the library, and the bar between them follows the arrow keys.
    const box = (sel) => page.locator(sel).boundingBox();
    const svc = await box('.show-left .service-panel');
    expect(svc.y + svc.height).toBeLessThanOrEqual((await box('.show-left .library-panel')).y);
    const bar = page.locator('.show-left .split-bar');
    await bar.press('ArrowDown');
    await expect.poll(async () => (await box('.show-left .service-panel')).height).toBeGreaterThan(svc.height + 10);
    await bar.press('ArrowUp');
    await expect.poll(async () => Math.round((await box('.show-left .service-panel')).height)).toBe(Math.round(svc.height));
    await bar.evaluate((el) => el.blur());
    expect(await clippedIn(page, PANELS)).toEqual([]);
    // The mask buttons and the Next card are whole at this size.
    for (const sel of ['.show-side .mask-black', '.show-side .mask-theme', '.show-side .mask-normal', '.show-next .sg-card']) {
      const inside = await page.locator(sel).first().evaluate((el) => {
        const r = el.getBoundingClientRect();
        const p = el.closest('.show-side')?.getBoundingClientRect() || { top: 0, bottom: innerHeight };
        return r.height > 0 && r.top >= p.top - 1 && r.bottom <= Math.min(p.bottom, innerHeight) + 1;
      });
      expect(inside, `${sel} is whole`).toBe(true);
    }
    await evidence(page, ti, 'show');
    await expect(page).toHaveScreenshot('show.png');

    // A double click in the library opens the preview area under the slides.
    await page.locator('.show-left .library-panel .compact-row').first().dblclick();
    await expect(page.locator('.show-preview .sg-card').first()).toBeVisible();
    expect(await clippedIn(page, PANELS + ', .show-preview')).toEqual([]);
    await evidence(page, ti, 'show-preview');
  });

  test('menus: every entry inside the window and not cut off', async ({ page, lang }, ti) => {
    await openConsole(page, lang);
    for (let n = 0; n < 5; n++) {
      const dd = await openMenu(page, n);
      await expect(dd).toBeVisible();
      expect(await clippedIn(page, '.menubar .dropdown')).toEqual([]);
      if (n === 1) await evidence(page, ti, 'menu-view');
      await page.keyboard.press('Escape');
      await expect(dd).toBeHidden();
    }
  });
});
