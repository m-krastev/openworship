// The kit's dialogs and menus (src/lib/ui) during a service: Escape closes one thing at a time, the
// keyboard stays in the dialog, typed text isn't lost, and a clicker keeps moving the slides.
import { test, expect, answer, openConsole, chooseLayout, openMenu } from './helpers.js';

const inDialog = (page) => page.evaluate(() => !!document.activeElement?.closest('[role="dialog"]'));
const slideIndex = async (api) => (await api.state()).layers.slide.slide_index;

test.beforeEach(({}, ti) => {
  test.skip(!ti.project.name.endsWith('1280'), 'behaviour, not looks: one size is enough');
});

test('Tab goes round inside a dialog, both ways', async ({ page, lang, t }) => {
  await openConsole(page, lang);
  const dd = await openMenu(page, 3);
  await dd.locator('button', { hasText: t('sc_menu') }).click();
  await expect(page.locator('[role="dialog"]')).toBeVisible();
  expect(await inDialog(page), 'the dialog has the focus when it opens').toBe(true);
  await page.keyboard.press('Shift+Tab');
  expect(await inDialog(page), 'Shift+Tab from the start').toBe(true);
  await page.keyboard.press('Tab');
  expect(await inDialog(page), 'Tab from the end').toBe(true);
  // A click beside the dialog neither closes it nor takes the focus out.
  await page.mouse.click(4, 400);
  await expect(page.locator('[role="dialog"]')).toBeVisible();
  await page.keyboard.press('Tab');
  expect(await inDialog(page), 'after a click outside').toBe(true);
});

test('one Escape closes one dialog; nothing behind it, and never the projector', async ({ page, api, lang, t }) => {
  await api.patchSettings({ shortcuts: { desktop: ['D', 'Escape'] } });
  await api.addSongs('Amazing Grace');
  await api.goLive(0);
  await openConsole(page, lang);
  const dd = await openMenu(page, 2);
  await dd.locator('.sub-trigger', { hasText: t('songs') }).hover();
  await dd.locator('button', { hasText: t('song_maintenance') }).click();
  const dlg = page.locator('[role="dialog"]');
  await expect(dlg).toHaveCount(1);
  await page.keyboard.press('Escape');
  await expect(dlg).toHaveCount(0);
  expect((await api.state()).layers.mask).toBe('normal');
});

test('a note asks before typed text is thrown away', async ({ page, api, lang, t }) => {
  await api.addSongs('Amazing Grace');
  await openConsole(page, lang);
  const note = async () => {
    await page.locator('.service-item-row').first().click({ button: 'right' });
    await page.locator('.ctx-menu button', { hasText: t('edit_note') }).click();
    return page.locator('[role="dialog"] textarea');
  };
  // Unchanged: Escape just closes it.
  await expect(await note()).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(page.locator('[role="dialog"]')).toHaveCount(0);
  // Changed: "no" keeps it open with the text, "yes" closes it.
  const box = await note();
  await box.fill('два пъти припева');
  await page.keyboard.press('Escape');
  await answer(page, false);
  await expect(box).toHaveValue('два пъти припева');
  await page.keyboard.press('Escape');
  await expect(page.locator('.ow-ask')).toBeVisible();
  await page.keyboard.press('Escape'); // the question's own Escape is "no" too
  await expect(page.locator('.ow-ask')).toHaveCount(0);
  await expect(box).toHaveValue('два пъти припева');
  await page.keyboard.press('Escape');
  await answer(page);
  await expect(page.locator('[role="dialog"]')).toHaveCount(0);
});

test('a menu left open: the clicker still moves the slides, a press elsewhere closes it', async ({ page, api, lang }) => {
  await api.addSongs('Amazing Grace');
  await api.goLive(0);
  await openConsole(page, lang);
  await openMenu(page, 1);
  await expect(page.locator('.menubar .dropdown')).toBeVisible();
  await page.keyboard.press('PageDown');
  await api.waitState((s) => s.layers.slide.slide_index === 1, 'Page Down with a menu open');
  await page.keyboard.press('ArrowDown');
  await api.waitState((s) => s.layers.slide.slide_index === 2, 'arrow with a menu open');
  // Another menu: one press switches to it.
  await openMenu(page, 2);
  await expect(page.locator('.menubar .dropdown')).toHaveCount(1);
  await page.locator('.menubar').click({ position: { x: 1200, y: 16 } }); // its empty end
  await expect(page.locator('.menubar .dropdown')).toHaveCount(0);
});

test('the menu works from the keyboard once the focus is in it', async ({ page, api, lang, t }) => {
  await api.addSongs('Amazing Grace');
  await api.goLive(0);
  await openConsole(page, lang);
  const dd = await openMenu(page, 0);
  await dd.locator('[role="menuitem"]').first().focus();
  await page.keyboard.press('ArrowDown');
  await expect(dd.locator('[role="menuitem"]').nth(1)).toBeFocused();
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('ArrowUp');
  await expect(dd.locator('> [role="menuitem"]').last()).toBeFocused();
  // Into the Import submenu and back.
  const importMenu = dd.locator('.sub-trigger', { hasText: t('menu_import') });
  await importMenu.focus();
  await page.keyboard.press('ArrowRight');
  await expect(dd.locator('.submenu [role="menuitem"]').first()).toBeFocused();
  await page.keyboard.press('ArrowLeft');
  await expect(importMenu).toBeFocused();
  expect(await slideIndex(api), 'the slides stay').toBe(0);
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('Enter');
  await expect(page.locator('.wz-window')).toBeVisible();
});

test('after a dialog opened with the mouse, Space moves the slide and does not open it again', async ({ page, api, lang }) => {
  await api.addSongs('Amazing Grace');
  await api.goLive(0);
  await openConsole(page, lang);
  await page.locator('.ov-panel [data-new-overlay]').click();
  await page.locator('.ov-menu [data-template="blank"]').click();
  await expect(page.locator('.le-window')).toBeVisible();
  await page.locator('.le-window .ow-dialog-close').click();
  await expect(page.locator('.le-window')).toHaveCount(0);
  await page.keyboard.press('Space');
  await api.waitState((s) => s.layers.slide.slide_index === 1, 'Space = next slide');
  await expect(page.locator('.ov-menu, [role="dialog"]')).toHaveCount(0);
});

test('a right-click near the bottom corner: the whole menu is on screen', async ({ page, api, lang }) => {
  await api.addSongs('Amazing Grace');
  await openConsole(page, lang);
  await page.locator('.service-item-row').first().dispatchEvent('contextmenu', { clientX: 1275, clientY: 795, button: 2 });
  const box = await page.locator('.ctx-menu').boundingBox();
  const vp = page.viewportSize();
  expect(box.x + box.width).toBeLessThanOrEqual(vp.width);
  expect(box.y + box.height).toBeLessThanOrEqual(vp.height);
});

test('the live section button is red, and amber while the projector is black', async ({ page, api, lang }) => {
  await api.addSongs('Amazing Grace');
  await api.goLive(0);
  await openConsole(page, lang);
  for (const layout of ['classic', 'show']) {
    await chooseLayout(page, layout);
    const btn = page.locator('.section-btn.active').first();
    await expect(btn).toHaveCSS('border-top-color', 'rgb(239, 68, 68)');
    await page.keyboard.press('.');
    await api.waitState((s) => s.layers.mask === 'black', 'black');
    await expect(btn).toHaveCSS('border-top-color', 'rgb(245, 158, 11)');
    await page.keyboard.press('.');
    await api.waitState((s) => s.layers.mask === 'normal', 'shown again');
  }
});

test('removing from the service asks, and removes that item even if the order changed meanwhile', async ({ page, api, lang, t }) => {
  await api.patchSettings({ confirm_service_delete: true });
  await api.addSongs('Amazing Grace', 'Велик е Бог');
  await openConsole(page, lang);
  await page.locator('.service-item-row').first().click({ button: 'right' });
  await page.locator('.ctx-menu .danger-item').click();
  await expect(page.locator('.ow-ask')).toContainText('Amazing Grace');
  await api.post('/api/service/move', { from: 0, to: 1 });
  await api.waitState((s) => s.service[0].title === 'Велик е Бог', 'moved from a phone');
  await expect(page.locator('.service-item-row').first()).toContainText('Велик е Бог');
  await answer(page);
  await api.waitState((s) => s.service.length === 1, 'removed');
  expect((await api.state()).service[0].title).toBe('Велик е Бог');
});

test('the console at rest: overlays are one row, the search says what it looks in', async ({ page, api, lang, t }) => {
  await openConsole(page, lang);
  const n = (await api.get('/api/overlays')).overlays?.length ?? 0;
  if (!n) expect((await page.locator('.ov-panel').boundingBox()).height).toBeLessThan(56);
  const field = page.locator('.library-panel .lib-search input');
  expect((await field.boundingBox()).width).toBeGreaterThan(120);
  await page.locator('.search-mode').click();
  await page.locator('.search-mode-menu [data-mode="author"]').click();
  await expect(page.locator('.search-mode-menu')).toHaveCount(0);
  await expect(field).toHaveAttribute('placeholder', `${t('song_search_author')}…`);
  await field.fill('John Newton');
  await expect(page.locator('.library-panel .compact-list .compact-row')).toHaveCount(1);
});
