// The console's own text size and font (Settings > General): of this computer, never on the slides,
// and with room for it on a small screen.
import { test, expect, alsoCut, chooseLayout, clippedIn, evidence, openConsole, openMenu } from './helpers.js';

test.beforeEach(({}, ti) => test.skip(!ti.project.name.endsWith('1280'), 'the small screen, once per language'));

const px = (page, selector) => page.locator(selector).first().evaluate((el) => parseFloat(getComputedStyle(el).fontSize));

test('chosen in Settings it is there at once and next time, here and nowhere else', async ({ page, api, context, lang, t }, ti) => {
  await api.addSongs('Amazing Grace');
  await api.goLive(0);
  await openConsole(page, lang);
  const projector = await context.newPage();
  await projector.goto('/display');
  await expect(projector.locator('.main-box')).toBeVisible();
  const slide = await px(projector, '.main-box');
  const card = await px(page, '.live-panel .main-box');
  const small = await px(page, '.menubar .menu-trigger');

  await page.keyboard.press('Control+Comma');
  await page.getByLabel(t('settings_ui_size')).fill('18');
  await page.keyboard.press('Tab');
  await page.getByLabel(t('settings_ui_font')).selectOption('Verdana');
  await expect.poll(() => px(page, '.menubar .menu-trigger')).toBeCloseTo(small * 18 / 14, 1);
  await evidence(page, ti, 'ui-text-settings');
  await page.reload();
  await expect(page.locator('.status-dot.online')).toHaveCount(1);
  expect(await px(page, '.menubar .menu-trigger')).toBeCloseTo(small * 18 / 14, 1);
  expect(await page.locator('.menubar .menu-trigger').first().evaluate((el) => getComputedStyle(el).fontFamily)).toContain('Verdana');

  // The slides are the same, on the projector and in the console's picture of it.
  await projector.reload();
  await expect(projector.locator('.main-box')).toBeVisible();
  expect(await px(projector, '.main-box')).toBe(slide);
  expect(await px(page, '.live-panel .main-box')).toBe(card);
  expect(await projector.locator('.main-box').evaluate((el) => getComputedStyle(el).fontFamily)).not.toContain('Verdana');

  await page.keyboard.press('Control+Comma');
  await expect(page.getByLabel(t('settings_ui_size'))).toHaveValue('18');
  await page.getByLabel(t('settings_ui_size')).fill('14');
  await page.keyboard.press('Tab');
  await page.getByLabel(t('settings_ui_font')).selectOption('');
  await expect.poll(() => px(page, '.menubar .menu-trigger')).toBe(small);
});

for (const [size, font] of [['16', ''], ['18', ''], ['18', 'Verdana']]) {
  test(`${size} px ${font}: nothing cut off`, async ({ page, api, lang, t }, ti) => {
    const bad = {};
    const check = async (where, root) => {
      // Hints in empty fields and the names of Bibles may end in "…".
      const found = [...(await clippedIn(page, root)), ...(await alsoCut(page, root))].filter((x) => !/^hint |Тестова Библия/.test(x));
      if (found.length) bad[where] = found;
      await evidence(page, ti, `ui-${size}${font}-${where}`);
    };
    await page.addInitScript(([size, font]) => {
      localStorage.setItem('ow_ui_text_size', size);
      localStorage.setItem('ow_ui_font', font);
    }, [size, font]);
    await api.addSongs('Amazing Grace', 'Велик е Бог');
    await api.goLive(1);
    await openConsole(page, lang);
    const PANELS = '.menubar, .panel, .show-side, .show-mid, .show-left, .section-bar, .deck-toolbar, .lib-toolbar';
    await check('console', PANELS);
    for (const [n, tab] of (await page.locator('.library-panel .tabs button').all()).entries()) {
      await tab.click();
      await check(`library-${n}`, '.library-panel');
    }
    await page.locator('.library-panel .tabs button').first().click();
    for (let n = 0; n < 5; n++) {
      await openMenu(page, n);
      await check(`menu-${n}`, '.dropdown');
      await page.keyboard.press('Escape');
    }
    await page.locator('.service-item-row').first().click({ button: 'right' });
    await check('context-menu', '.ow-menu');
    await page.getByRole('menuitem', { name: `${t('words_edit')}…` }).click();
    await check('words', '.words-dialog');
    await page.keyboard.press('Escape');
    await chooseLayout(page, 'show');
    await check('show', PANELS);
    await page.keyboard.press('Control+Comma');
    for (const tab of await page.locator('.dlg-window .dlg-nav button').all()) {
      await tab.click();
      await check(`settings-${await tab.getAttribute('data-tab')}`, '.dlg-window');
    }
    await page.keyboard.press('Escape');
    await expect(page.locator('.dlg-window')).toHaveCount(0);
    await page.locator('.library-panel .lib-toolbar .icon-btn').first().click();
    for (const [n, tab] of (await page.locator('.ed-window .ed-tabs button').all()).entries()) {
      await tab.click();
      await check(`editor-${n}`, '.ed-window');
    }
    expect(bad).toEqual({});
  });
}
