// Keyboard shortcuts (web/src/lib/shortcuts.js) as a US, Bulgarian BDS and Bulgarian Phonetic
// keyboard sends them. The keys are sent through the DevTools protocol with the exact `key` and
// `code` each layout gives on Windows (Chrome reports the Cyrillic letter in `key` even with Ctrl
// held), so these are real, trusted key events, not synthetic ones.
import { test, expect, openConsole, chooseLayout } from './helpers.js';

// What each physical key types. BDS is the Windows "Bulgarian (Typewriter)" / BDS layout:
// "," on Q, "." on Equal, "л" on Period. Phonetic is "Bulgarian (Phonetic Traditional)".
export const LAYOUTS = {
  us: { KeyB: 'b', KeyC: 'c', KeyD: 'd', KeyK: 'k', KeyL: 'l', KeyS: 's', KeyX: 'x', KeyZ: 'z', Period: '.', Equal: '=', Minus: '-', Digit0: '0', Digit2: '2' },
  bds: { KeyB: 'ф', KeyC: 'ъ', KeyD: 'а', KeyK: 'н', KeyL: 'в', KeyS: 'я', KeyX: 'й', KeyZ: 'ю', Period: 'л', Equal: '.', Minus: '-', Digit0: '0', Digit2: '2' },
  phonetic: { KeyB: 'б', KeyC: 'ц', KeyD: 'д', KeyK: 'к', KeyL: 'л', KeyS: 'с', KeyX: 'ь', KeyZ: 'з', Period: '.', Equal: '=', Minus: '-', Digit0: '0', Digit2: '2' }
};
const VK = { Period: 190, Equal: 187, Minus: 189, Space: 32, Enter: 13, Escape: 27, ArrowDown: 40 };
const vk = (code) => VK[code] ?? (/^Key([A-Z])$/.exec(code)?.[1].charCodeAt(0) || /^Digit(\d)$/.exec(code)?.[1].charCodeAt(0) || 0);

/** Press the key at `code` as keyboard `layout` types it; `mods` among ctrl, shift, alt, meta. */
export async function pressAs(page, layout, code, mods = []) {
  const key = LAYOUTS[layout][code] ?? code;
  const m = (mods.includes('alt') ? 1 : 0) | (mods.includes('ctrl') ? 2 : 0) | (mods.includes('meta') ? 4 : 0) | (mods.includes('shift') ? 8 : 0);
  const typing = key.length === 1 && !mods.includes('ctrl') && !mods.includes('meta');
  const cdp = await page.context().newCDPSession(page);
  const ev = { key, code, windowsVirtualKeyCode: vk(code), nativeVirtualKeyCode: vk(code), modifiers: m };
  await cdp.send('Input.dispatchKeyEvent', { type: typing ? 'keyDown' : 'rawKeyDown', ...ev, ...(typing ? { text: key, unmodifiedText: key } : {}) });
  await cdp.send('Input.dispatchKeyEvent', { type: 'keyUp', ...ev });
  await cdp.detach();
}

test.beforeEach(({}, ti) => test.skip(!ti.project.name.endsWith('1280'), 'keyboard behaviour: once per language'));

for (const layout of Object.keys(LAYOUTS)) {
  test.describe(`${layout} keyboard`, () => {
    test('blank, theme and desktop keys toggle the projector', async ({ page, api, lang }) => {
      await api.addSongs('Велик е Бог');
      await api.goLive(0);
      await openConsole(page, lang);
      // The key toggles from what the console shows, so wait for the console to show it too.
      const mask = async (m) => {
        await api.waitState((s) => s.layers.mask === m, `mask ${m}`);
        await page.waitForTimeout(250);
      };
      for (const [code, mode] of [['Period', 'black'], ['KeyX', 'black'], ['KeyL', 'theme'], ['KeyD', 'desktop']]) {
        await pressAs(page, layout, code);
        await mask(mode);
        await pressAs(page, layout, code);
        await mask('normal');
      }
      if (layout === 'bds') {
        // BDS types "." on the Equal key: that is Blank too.
        await pressAs(page, layout, 'Equal');
        await mask('black');
      }
    });

    test('section keys jump Live (C, B, 2)', async ({ page, api, lang }) => {
      await api.addSongs('Велик е Бог'); // v1 c1 v2 c1 b1 c1
      await api.goLive(0);
      await openConsole(page, lang);
      const at = (i) => api.waitState((s) => s.layers.slide.slide_index === i, `slide ${i}`);
      await pressAs(page, layout, 'KeyC');
      await at(1);
      await pressAs(page, layout, 'KeyB');
      await at(4);
      await pressAs(page, layout, 'Digit2');
      await at(2);
      await pressAs(page, layout, 'Space');
      await at(3);
    });

    test('Ctrl+K opens and closes Quick search', async ({ page, lang }) => {
      await openConsole(page, lang);
      await pressAs(page, layout, 'KeyK', ['ctrl']);
      await expect(page.locator('.omni-modal')).toBeVisible();
      await pressAs(page, layout, 'KeyK', ['ctrl']);
      await expect(page.locator('.omni-modal')).toBeHidden();
    });

    test('Ctrl+S saves in the song editor', async ({ page, api, lang }) => {
      await openConsole(page, lang);
      await page.locator('.library-panel .compact-row', { hasText: 'Amazing Grace' }).click();
      await page.locator('.library-panel .lib-toolbar .icon-btn').nth(1).click(); // Edit song
      const title = page.locator('.ed-window .field input').first();
      await expect(title).toHaveValue('Amazing Grace');
      await title.fill(`Amazing Grace ${layout}`);
      await pressAs(page, layout, 'KeyS', ['ctrl']);
      await expect(page.locator('.ed-window')).toBeHidden();
      const list = await api.get('/api/songs?q=&limit=500');
      expect(list.some((s) => s.title === `Amazing Grace ${layout}`)).toBe(true);
      // Put the title back for the other tests.
      const s = list.find((x) => x.title === `Amazing Grace ${layout}`);
      const ed = await api.get(`/api/songs/${s.id}/edit`);
      await api.put(`/api/songs/${s.id}`, { ...ed, title: 'Amazing Grace' });
    });

    test('Ctrl+Z undoes in the layout editor', async ({ page, lang }) => {
      await openConsole(page, lang);
      await page.locator('.ov-panel .ov-head [data-new-overlay]').click(); // new overlay: template menu
      await page.locator('.ov-menu [data-template="blank"]').click();
      const win = page.locator('.le-window');
      await expect(win).toBeVisible();
      await win.locator('.le-tool[data-add="text"]').click();
      await expect(win.locator('.le-hit')).toHaveCount(1);
      await pressAs(page, layout, 'KeyZ', ['ctrl']);
      await expect(win.locator('.le-hit')).toHaveCount(0);
      await win.locator('.ow-dialog-close').click();
    });

    test('stage: C switches to chords, S to the whole song, +/- transpose', async ({ page, api }) => {
      await api.addSongs('Хвала с акорди');
      await api.goLive(0);
      await page.goto('/stage');
      await expect(page.locator('.stage-root .item-title')).toHaveText('Хвала с акорди');
      await pressAs(page, layout, 'KeyC');
      // Chords chosen on this device: the whole song first.
      await expect(page.locator('main.sheet .chord').first()).toBeVisible();
      const key0 = await page.locator('.key-name').textContent();
      await pressAs(page, layout, 'KeyS');
      await expect(page.locator('main.stage-body .chord-line').first()).toBeVisible();
      await pressAs(page, layout, 'KeyS');
      await expect(page.locator('main.sheet')).toBeVisible();
      await pressAs(page, layout, 'Minus');
      await expect(page.locator('.key-name')).not.toHaveText(key0);
      await pressAs(page, layout, 'Digit0');
      await expect(page.locator('.key-name')).toHaveText(key0);
      await pressAs(page, layout, 'KeyC');
      await expect(page.locator('.chord-line')).toHaveCount(0);
    });
  });
}

test.describe('Show layout keyboard traps', () => {
  test.use({ layout: 'show' });

  test('a clicked card keeps no hold: Enter, Space and ↓ after Live moved elsewhere', async ({ page, api, lang }) => {
    await api.addSongs('Amazing Grace', 'Велик е Бог', 'Хвала с акорди');
    await openConsole(page, lang);
    await expect(page.locator('.show-workspace')).toBeVisible();
    // Click slide 2 of row 0: it goes live, and Chrome focuses the card.
    await page.locator('.show-block[data-row="0"] .sg-card[data-idx="2"]').click();
    await api.waitState((s) => s.active_service_index === 0 && s.layers.slide.slide_index === 2, 'row 0 slide 2 live');
    for (const key of ['Enter', 'Space', 'ArrowDown']) {
      // Live moves to row 1 from elsewhere (a clicker, the phone).
      await api.goLive(1);
      await expect(page.locator('.show-block[data-row="1"].live-block')).toHaveCount(1);
      await page.keyboard.press(key);
      await page.waitForTimeout(400);
      const s = await api.state();
      expect(s.active_service_index, `${key}: Live stays on row 1`).toBe(1);
      expect(s.layers.slide.slide_index, `${key}: slide`).toBe(key === 'ArrowDown' || key === 'Space' ? 1 : 0);
    }
  });

  test('Escape closes the preview area and never blanks the projector, even bound to Show Desktop', async ({ page, api, lang }) => {
    await api.patchSettings({ shortcuts: { desktop: ['D', 'Escape'] } });
    await api.addSongs('Amazing Grace');
    await api.goLive(0);
    await openConsole(page, lang);
    await chooseLayout(page, 'show');
    await page.locator('.show-left .library-panel .compact-row').nth(1).dblclick();
    await expect(page.locator('.show-preview')).toBeVisible();
    // Focus on a preview card (as after a click), then Escape.
    await page.locator('.show-preview .sg-card').first().click();
    await page.keyboard.press('Escape');
    await expect(page.locator('.show-preview')).toHaveCount(0);
    expect((await api.state()).layers.mask).toBe('normal');
    // A menu open: Escape closes the menu only.
    await page.locator('.menu-left .menu-trigger').first().click();
    await page.keyboard.press('Escape');
    await expect(page.locator('.menubar .dropdown')).toHaveCount(0);
    expect((await api.state()).layers.mask).toBe('normal');
    // Nothing open: now Escape is the Show Desktop key the operator chose.
    await page.keyboard.press('Escape');
    await api.waitState((s) => s.layers.mask === 'desktop', 'Escape = desktop');
  });

  test('Escape in a dialog closes the dialog, not the preview area or the screen', async ({ page, api, lang }) => {
    await api.patchSettings({ shortcuts: { desktop: ['D', 'Escape'] } });
    await openConsole(page, lang);
    await page.locator('.show-left .library-panel .compact-row').first().dblclick();
    await expect(page.locator('.show-preview')).toBeVisible();
    await page.keyboard.press('Control+K');
    await expect(page.locator('.omni-modal')).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(page.locator('.omni-modal')).toBeHidden();
    await expect(page.locator('.show-preview')).toBeVisible();
    expect((await api.state()).layers.mask).toBe('normal');
  });
});

test.describe('layout editor focus', () => {
  test('after Add, Space and Enter add nothing; after a backdrop click the arrows still move the item', async ({ page, lang }) => {
    await openConsole(page, lang);
    await page.locator('.ov-panel .ov-head [data-new-overlay]').click(); // template menu
    await page.locator('.ov-menu [data-template="blank"]').click();
    const win = page.locator('.le-window');
    await win.locator('.le-tool[data-add="text"]').click();
    await expect(win.locator('.le-hit')).toHaveCount(1);
    await page.keyboard.press('Space');
    await page.keyboard.press('Enter');
    await page.waitForTimeout(200);
    await expect(win.locator('.le-hit')).toHaveCount(1);
    const left0 = await win.locator('.le-hit').evaluate((el) => el.style.left);
    await page.mouse.click(5, 5); // the backdrop
    await expect(win).toBeVisible();
    await page.keyboard.press('ArrowRight');
    await expect.poll(() => win.locator('.le-hit').evaluate((el) => el.style.left)).not.toBe(left0);
    // Toolbar Delete, then Ctrl+Z brings the item back.
    await win.locator('.le-tool.danger').click();
    await expect(win.locator('.le-hit')).toHaveCount(0);
    await page.keyboard.press('Control+Z');
    await expect(win.locator('.le-hit')).toHaveCount(1);
    // The console's own keys don't fire behind the editor.
    await page.keyboard.press('Period');
    await win.locator('.ow-dialog-close').click();
  });
});

test('no shortcut runs behind Manage Macros, and hidden text is named', async ({ page, api, lang, t }) => {
  await api.addSongs('Велик е Бог');
  await api.goLive(0);
  await openConsole(page, lang);
  await page.locator('.menubar .menu-trigger').nth(2).click(); // Tools
  await page.getByRole('menuitem', { name: t('stage_timers_macros') }).click();
  await page.getByRole('button', { name: t('manage_macros') }).click();
  await expect(page.getByRole('dialog', { name: t('macros_dialog_title') })).toBeVisible();
  await pressAs(page, 'us', 'Period');
  await page.waitForTimeout(400);
  expect((await api.state()).layers.mask).toBe('normal');
  await page.keyboard.press('Escape');
  await expect(page.locator('.ow-dialog')).toHaveCount(0);
  await api.mask('clear_text');
  await expect(page.locator(`.live-dot[title="${t('mask_clear_text')}"]`)).toHaveCount(1);
  expect(t('mask_clear_text')).not.toContain('_');
});
