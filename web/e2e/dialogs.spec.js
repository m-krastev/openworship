// Every dialog the menus open, in both languages and at both sizes: inside the window, nothing
// cut off, and closed again with its own button or Escape. Screenshots go to the evidence folder.
import { test, expect, openConsole, clippedIn, evidence, openMenu } from './helpers.js';

// [menu index, i18n key of the entry, name for the screenshot, its submenu]
const ENTRIES = [
  [2, 'stage_timers_macros', 'stage-timers'],
  [2, 'qr_remote', 'qr'],
  [2, 'song_maintenance', 'song-maintenance', 'songs'],
  [2, 'find_duplicates', 'duplicates', 'songs'],
  [2, 'bk_menu', 'backups'],
  [3, 'sc_menu', 'shortcuts'],
  [4, 'about_app', 'about'],
  [0, 'print_service', 'print']
];

const DIALOG = '[role="dialog"]';

for (const [menu, key, name, sub] of ENTRIES) {
  test(`dialog: ${name}`, async ({ page, api, lang, t }, ti) => {
    await api.addSongs('Amazing Grace', 'Велик е Бог');
    await openConsole(page, lang);
    const dd = await openMenu(page, menu);
    if (sub) await dd.locator('.sub-trigger', { hasText: t(sub) }).hover();
    await dd.locator('button', { hasText: t(key) }).first().click();
    const dlg = page.locator(DIALOG).last();
    await expect(dlg).toBeVisible();
    await page.waitForTimeout(300);
    expect(await clippedIn(page, DIALOG)).toEqual([]);
    const box = await dlg.boundingBox();
    const vp = page.viewportSize();
    expect(box.y >= 0 && box.x >= 0 && box.y + box.height <= vp.height + 1 && box.x + box.width <= vp.width + 1, 'inside the window').toBe(true);
    await evidence(page, ti, `dialog-${name}`);
    // The built-in macros are named in the console's language.
    if (name === 'stage-timers') {
      // Everything in reach at 1280x800: Dim, the last of them, without scrolling.
      expect(await dlg.locator('input[type=range]').evaluate((el) => { const b = el.closest('[class*=body]'); return b.scrollHeight - b.clientHeight; })).toBeLessThanOrEqual(1);
    }
    if (name === 'stage-timers') await expect(dlg.locator('.macro-btn').first()).toHaveText(t('macro_start-worship'));
    // Escape or its close/cancel button closes it.
    await page.keyboard.press('Escape');
    if (await dlg.isVisible()) {
      const close = dlg.locator(`button[title="${t('close')}"], button[aria-label="${t('close')}"], button:has-text("${t('close')}"), button:has-text("${t('cancel')}")`).first();
      await close.click();
    }
    await expect(page.locator(DIALOG)).toHaveCount(0);
  });
}

test('song import wizard (File > Import > Songs)', async ({ page, lang, t }, ti) => {
  await openConsole(page, lang);
  const dd = await openMenu(page, 0);
  await dd.locator('.sub-trigger', { hasText: t('menu_import') }).hover();
  await dd.locator('.submenu button', { hasText: t('import_songs_menu') }).click();
  const dlg = page.locator(DIALOG).last();
  await expect(dlg).toBeVisible();
  expect(await clippedIn(page, DIALOG)).toEqual([]);
  await evidence(page, ti, 'dialog-song-import');
  await page.keyboard.press('Escape');
  await expect(page.locator(DIALOG)).toHaveCount(0);
});

test('login page', async ({ page, lang }, ti) => {
  // This computer is never asked for the password: pretend to be another device.
  await page.route('**/api/auth/status', (r) => r.fulfill({ json: { logged_in: false, password_set: true, language: lang } }));
  await page.goto('/login');
  await expect(page.locator('input[type="password"]').first()).toBeVisible();
  expect(await clippedIn(page, 'body')).toEqual([]);
  await evidence(page, ti, 'login');
});

test('phone remote', async ({ page, api, lang }, ti) => {
  test.skip(!ti.project.name.endsWith('1280'), 'one size is enough for the phone page');
  await api.addSongs('Велик е Бог');
  await api.goLive(0);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('/remote');
  await expect(page.locator('body')).toContainText('Велик е Бог');
  expect(await clippedIn(page, 'body')).toEqual([]);
  await evidence(page, ti, 'remote-phone');
});
