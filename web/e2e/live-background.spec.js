// OpenLP's "Replace Background": a library picture behind the live text, and back to the theme's.
import { test, expect, openConsole, clippedIn, dataDir, evidence } from './helpers.js';
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';

/** A 1280x720 picture: a light sky over green, so readable text over it can be judged by eye. */
function picture(name, sky) {
  const [w, h] = [1280, 720];
  const raw = Buffer.alloc(h * (1 + w * 3));
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const hill = y > 470 + 60 * Math.sin(x / 170);
      raw.set(hill ? [70, 120 - (y - 470) / 5, 60] : sky.map((c) => Math.max(0, c - y / 6)), y * (1 + w * 3) + 1 + x * 3);
    }
  }
  const chunk = (type, data) => {
    const body = Buffer.concat([Buffer.from(type), data]);
    const len = Buffer.alloc(4);
    len.writeUInt32BE(data.length);
    const crc = Buffer.alloc(4);
    crc.writeUInt32BE(zlib.crc32(body));
    return Buffer.concat([len, body, crc]);
  };
  const head = Buffer.alloc(13);
  head.writeUInt32BE(w, 0);
  head.writeUInt32BE(h, 4);
  head.set([8, 2, 0, 0, 0], 8);
  const file = path.join(dataDir(), '..', name);
  fs.writeFileSync(file, Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', head), chunk('IDAT', zlib.deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]));
  return file;
}

let ids;
let folder;
test.beforeEach(async ({ api }) => {
  const r = await api.post('/api/images/add', { paths: [picture('sky.png', [205, 225, 245]), picture('dusk.png', [240, 170, 120])] });
  ids = r.ids;
  folder = (await api.post('/api/images/folders', { name: 'Есен' })).id;
});
test.afterEach(async ({ api }) => {
  await api.post('/api/images/delete', { ids });
  await api.del(`/api/images/folders/${folder}`);
});

async function imagesTab(page, t) {
  await page.getByTitle(t('media_tab'), { exact: true }).first().click();
  await page.locator('.media-kinds').getByText(t('remote_kind_images'), { exact: true }).click();
  await expect(page.locator('.lib-row', { hasText: 'sky.png' })).toBeVisible();
}
const menuItem = (page, t) => page.locator('.lib-menu').getByRole('menuitem', { name: t('pic_live_bg'), exact: true });
const notice = (page) => page.locator('.live-bg');

for (const layout of ['classic', 'show']) {
  test.describe(layout, () => {
    test.use({ layout });

    test('a picture goes behind the live text from its right-click menu, and one button takes it off', async ({ page, context, api, lang, t }, info) => {
      await api.addSongs('Amazing Grace', 'Велик е Бог');
      await api.goLive(1);
      const projector = await context.newPage();
      await projector.goto('/display');
      const replaced = projector.locator('.bg-replaced');
      await expect(projector.locator('.main-text')).toBeVisible();

      await openConsole(page, lang);
      await imagesTab(page, t);
      await expect(notice(page)).toHaveCount(0);
      await expect(replaced).toHaveCount(0);
      // The buttons that black out the screen don't move when the sign comes and goes.
      const black = page.locator('.live-panel').getByTitle(t('blank_screen')).first();
      const place = await black.boundingBox();
      const textStyle = await projector.locator('.main-box').getAttribute('style');

      await page.locator('.lib-row', { hasText: 'sky.png' }).click({ button: 'right' });
      await expect(menuItem(page, t)).toBeInViewport({ ratio: 1 });
      await evidence(page, info, `${layout}-menu`);
      await menuItem(page, t).click();
      await expect(notice(page)).toContainText(t('live_bg_on'));
      await expect(replaced).toBeVisible();
      await expect(page.locator('.live-monitor .bg-replaced')).toBeVisible();
      expect(await clippedIn(page, '.live-panel')).toEqual([]);
      expect(await black.boundingBox()).toEqual(place);
      // The theme's text stays as it was; the Dim setting lies between it and the picture.
      expect(await projector.locator('.main-box').getAttribute('style')).toBe(textStyle);
      await expect(projector.locator('.scrim-layer')).toBeVisible();
      await evidence(page, info, `${layout}-replaced`);
      await evidence(projector, info, `${layout}-projector`);

      // Another slide keeps it; "Theme" shows it without the words.
      await api.post('/api/live/next');
      await expect(replaced).toBeVisible();
      await api.mask('theme');
      await expect(projector.locator('.main-text')).toHaveCount(0);
      await expect(replaced).toBeVisible();
      await api.mask('normal');

      const reset = notice(page).getByRole('button', { name: t('live_bg_reset'), exact: true });
      await reset.click();
      await expect(notice(page)).toHaveCount(0);
      await expect(replaced).toHaveCount(0);
      await expect(projector.locator('.scrim-layer')).toHaveCount(0);

      // Another item goes live with its theme's background.
      await api.post('/api/live/background', { image_id: ids[1] });
      await expect(replaced).toBeVisible();
      await api.goLive(0);
      await expect(replaced).toHaveCount(0);
      await expect(notice(page)).toHaveCount(0);
    });
  });
}

test('only one picture, and only with text live', async ({ page, api, lang, t }) => {
  await openConsole(page, lang);
  await imagesTab(page, t);
  const sky = page.locator('.lib-row', { hasText: 'sky.png' });
  await sky.click({ button: 'right' });
  await expect(menuItem(page, t)).toBeDisabled();
  await page.keyboard.press('Escape');

  await api.addSongs('Amazing Grace');
  await api.goLive(0);
  await sky.click({ button: 'right' });
  await expect(menuItem(page, t)).toBeEnabled();
  await page.keyboard.press('Escape');

  await sky.click();
  const dusk = page.locator('.lib-row', { hasText: 'dusk.png' });
  await dusk.click({ modifiers: ['Shift'] });
  await dusk.click({ button: 'right' });
  await expect(page.locator('.lib-menu')).toBeVisible();
  await expect(menuItem(page, t)).toHaveCount(0);
  await page.keyboard.press('Escape');
  await page.locator('.folder-row', { hasText: 'Есен' }).click({ button: 'right' });
  await expect(page.locator('.lib-menu')).toBeVisible();
  await expect(menuItem(page, t)).toHaveCount(0);
});

test('a picture that cannot be loaded leaves the theme on the projector; other outputs never get one', async ({ page, api }) => {
  await api.addSongs('Amazing Grace');
  await api.goLive(0);
  await api.post('/api/live/background', { image_id: ids[0] });
  await page.route('**/api/live/background?*', (r) => r.fulfill({ status: 404 }));
  const refused = page.waitForResponse('**/api/live/background?*');
  await page.goto('/display');
  await refused;
  await expect(page.locator('.main-text')).toBeVisible();
  await expect(page.locator('.bg-layer')).toHaveCount(1);
  await expect(page.locator('.bg-replaced')).toHaveCount(0);
  await expect(page.locator('.scrim-layer')).toHaveCount(0);
  await page.unroute('**/api/live/background?*');

  await page.goto('/display');
  await expect(page.locator('.bg-replaced')).toBeVisible();
  await api.put('/api/outputs/key', { id: 'key', name: 'Key', background: 'transparent' });
  try {
    for (const url of ['/display/key', '/stage', '/obs']) {
      await page.goto(url);
      await expect(page.getByText('Amazing grace', { exact: false }).first()).toBeVisible();
      await expect(page.locator('.bg-replaced')).toHaveCount(0);
      expect(await page.evaluate(() => performance.getEntriesByType('resource').filter((r) => r.name.includes('/api/live/background')).length), url).toBe(0);
    }
  } finally {
    await api.del('/api/outputs/key');
  }
});
