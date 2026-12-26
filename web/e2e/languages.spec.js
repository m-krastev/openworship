// The languages with a file of their own (web/src/lib/locales/): the console, Settings, the song editor,
// the phone remote, the login page and the stage view have room for their texts. Every other test runs in English and Bulgarian.
import fs from 'node:fs';
import { test, expect, chooseLayout, clippedIn, evidence, openMenu } from './helpers.js';

const texts = (id) => JSON.parse(fs.readFileSync(new URL(`../src/lib/locales/${id}.json`, import.meta.url), 'utf8'));

/** What `clippedIn` leaves out: hints in empty fields, and buttons whose text takes a line too many. */
const alsoCut = (page, root) =>
  page.evaluate((rootSel) => {
    const bad = new Set();
    const ctx = document.createElement('canvas').getContext('2d');
    for (const r of document.querySelectorAll(rootSel)) {
      for (const el of r.querySelectorAll('input[placeholder]')) {
        const cs = getComputedStyle(el);
        ctx.font = `${cs.fontWeight} ${cs.fontSize} ${cs.fontFamily}`;
        const over = ctx.measureText(el.placeholder).width - (el.clientWidth - parseFloat(cs.paddingLeft) - parseFloat(cs.paddingRight));
        if (el.clientWidth && over > 1) bad.add(`hint "${el.placeholder}": ${Math.round(over)}px too long`);
      }
      for (const el of r.querySelectorAll('button')) {
        if (el.clientHeight && el.scrollHeight > el.clientHeight + 2) bad.add(`button "${el.textContent.trim()}": too tall`);
      }
    }
    return [...bad];
  }, root);

test.beforeEach(({}, ti) => test.skip(ti.project.name !== 'en-1280', 'once: the test sets the language itself'));

for (const id of ['de', 'es', 'fr', 'pl', 'pt-BR', 'ro', 'ru']) {
  test(`${id}: nothing cut off in the console, Settings, the song editor and on the phone`, async ({ page, api }, ti) => {
    const t = texts(id);
    const bad = {};
    const check = async (where, root = 'body') => {
      const found = [...(await clippedIn(page, root)), ...(await alsoCut(page, root))];
      if (found.length) bad[where] = found;
      await evidence(page, ti, `${id}-${where}`);
    };
    await api.patchSettings({ language: id });
    await api.addSongs('Amazing Grace');
    await api.goLive(0);
    // The first menu ever drawn is in the language: no moment of English.
    await page.addInitScript(() => {
      new MutationObserver(() => {
        window.firstMenu ??= document.querySelector('.menubar .menu-trigger')?.textContent.trim();
      }).observe(document, { childList: true, subtree: true });
    });
    await page.goto('/control');
    await expect(page.locator('.status-dot.online')).toHaveCount(1);
    expect(await page.evaluate(() => window.firstMenu)).toBe(t.menu_file);
    await expect(page.locator('html')).toHaveAttribute('lang', id);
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

    await chooseLayout(page, 'show');
    await check('show', PANELS);
    await chooseLayout(page, 'classic');

    await page.keyboard.press('Control+Comma');
    for (const tab of await page.locator('.dlg-window .dlg-nav button').all()) {
      await tab.click();
      await check(`settings-${await tab.getAttribute('data-tab')}`, '.dlg-window');
    }
    await page.keyboard.press('Escape');
    await expect(page.locator('.dlg-window')).toHaveCount(0);

    await page.locator('.library-panel .lib-toolbar .icon-btn').first().click(); // New song
    for (const tab of await page.locator('.ed-window .ed-tabs button').all()) {
      await tab.click();
      await check(`editor-${await tab.evaluate((el) => [...el.parentElement.children].indexOf(el))}`, '.ed-window');
    }

    await page.setViewportSize({ width: 390, height: 844 });
    await page.goto('/remote');
    await expect(page.locator('body')).toContainText('Amazing Grace');
    for (const [n, tab] of (await page.locator('nav.tabs button').all()).entries()) {
      await tab.click();
      await check(`remote-${n}`);
    }
    // Shown to others in the network only; sent on to the console here.
    await page.route('**/api/auth/status', (r) => r.fulfill({ json: { logged_in: false, password_set: true, language: id } }));
    await page.goto('/login');
    await expect(page.locator('select')).toHaveValue(id);
    await check('login');
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.goto('/stage');
    await expect(page.locator('body')).toContainText('Amazing grace');
    await check('stage');
    expect(bad).toEqual({});
  });
}

test('another language chosen in Settings is there at once', async ({ page, api }) => {
  await page.goto('/control');
  await page.keyboard.press('Control+Comma');
  await page.locator('.dlg-window select').first().selectOption('ru');
  await expect(page.locator('.menubar .menu-trigger').first()).toHaveText(texts('ru').menu_file);
  await expect.poll(async () => (await api.get('/api/settings')).language).toBe('ru');
});
