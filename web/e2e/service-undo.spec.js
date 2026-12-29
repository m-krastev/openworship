// Undo and redo of the service list (never of what is live), and service templates.
import { test, expect, answer, openConsole, openMenu, clippedIn, evidence } from './helpers.js';

test.beforeEach(({}, ti) => test.skip(!ti.project.name.endsWith('1280'), 'behaviour: once per language'));

const rows = (page) => page.locator('.service-panel .service-item-row .svc-title');
const star = (page) => page.locator('.service-head .svc-star');

test('undo and redo change the list, never the live slide, and the live mark stays right', async ({ page, api, lang, t }, ti) => {
  await api.addSongs('Amazing Grace', 'Велик е Бог', 'Песен 01');
  await api.goLive(1, 2);
  const live = (await api.state()).layers.slide;
  await openConsole(page, lang);
  const marked = page.locator('.service-panel .service-item-row.active-service .svc-title');
  await expect(marked).toHaveText('Велик е Бог');

  // A phone takes the live item out; the console brings it back.
  await api.post('/api/service/remove/1');
  await expect(rows(page)).toHaveText(['Amazing Grace', 'Песен 01']);
  await expect(marked).toHaveCount(0);
  await page.keyboard.press('Control+U');
  await expect(rows(page)).toHaveText(['Amazing Grace', 'Велик е Бог', 'Песен 01']);
  await expect(marked).toHaveText('Велик е Бог');
  await page.keyboard.press('Control+Shift+U');
  await expect(rows(page)).toHaveCount(2);
  await page.keyboard.press('Control+U');
  await expect(rows(page)).toHaveCount(3);

  // Another item moves over the live one: the mark stays on its item, there and back. The
  // selected row stays the same item too.
  await rows(page).nth(0).click();
  await page.locator('.service-panel').getByTitle(t('move_down')).click();
  await page.locator('.service-panel').getByTitle(t('move_down')).click();
  await expect(rows(page)).toHaveText(['Велик е Бог', 'Песен 01', 'Amazing Grace']);
  await expect(page.locator('.service-item-row.selected .svc-title')).toHaveText('Amazing Grace');
  await expect(marked).toHaveText('Велик е Бог');
  await page.keyboard.press('Control+U');
  await page.keyboard.press('Control+U');
  await expect(rows(page)).toHaveText(['Amazing Grace', 'Велик е Бог', 'Песен 01']);
  await expect(marked).toHaveText('Велик е Бог');
  await expect(page.locator('.service-item-row.selected .svc-title')).toHaveText('Amazing Grace');
  await page.keyboard.press('Control+Shift+U');
  await page.keyboard.press('Control+Shift+U');
  await expect(rows(page)).toHaveText(['Велик е Бог', 'Песен 01', 'Amazing Grace']);

  // New Service, and back.
  await api.post('/api/service/clear');
  await expect(rows(page)).toHaveCount(0);
  await page.keyboard.press('Control+U');
  await expect(rows(page)).toHaveCount(3);
  await expect(marked).toHaveText('Велик е Бог');
  expect((await api.state()).layers.slide).toEqual(live);
  await evidence(page, ti, 'service-undo');

  // Ctrl+Z is still Live's and leaves the list alone.
  await page.keyboard.press('Control+Z');
  await api.waitState((s) => s.layers.slide.slide_index !== live.slide_index, 'Live undone');
  await expect(rows(page)).toHaveCount(3);
});

test.describe('Show', () => {
  test.use({ layout: 'show' });

  test('after undo, the slide that is clicked is the one the hall sees, and the mark is on it', async ({ page, api, lang }) => {
    const st = await api.addSongs('Велик е Бог');
    const { id, slides } = st.service[0];
    await api.goLive(0);
    const had = slides.map((s) => s.raw_text);
    const turned = [1, 0, ...had.keys()].filter((v, i, all) => all.indexOf(v) === i).map((from) => ({ from, text: had[from] }));
    await api.post('/api/words', { id, had, slides: turned });
    await openConsole(page, lang);
    await page.keyboard.press('Control+u');
    await api.waitState((s) => s.service[0].slides[0].raw_text === had[0], 'undone');
    const cards = page.locator('.show-block.live-block .sg-card');
    const hall = async () => {
      const { item, slide_index } = (await api.state()).layers.slide;
      return item.slides[slide_index].raw_text;
    };
    for (const i of [0, 1, 0]) {
      await cards.nth(i).click();
      await expect.poll(hall).toBe(had[i]);
      await expect(cards.nth(i)).toHaveClass(/selected/);
    }
  });
});

test('a double click on a slide under a service item goes live once, with that slide', async ({ page, api, lang }) => {
  await api.addSongs('Велик е Бог');
  await openConsole(page, lang);
  await page.locator('.svc-caret').first().click();
  const sent = [];
  page.on('request', (r) => r.method() === 'POST' && /\/api\/(live|service)/.test(r.url()) && sent.push(new URL(r.url()).pathname));
  await page.locator('.svc-child').nth(1).dblclick();
  await api.waitState((s) => s.layers.slide.item && s.layers.slide.slide_index === 1, 'live at the second slide');
  await expect(page.locator('.svc-child').nth(1)).toHaveClass(/active-service/);
  expect(sent).toEqual(['/api/live']);
});

test('the seconds of the loop, opened and closed again, leave the clicker its keys', async ({ page, api, lang, t }) => {
  await api.addSongs('Велик е Бог');
  await api.goLive(0);
  await api.post('/api/live/loop', { enabled: true, interval_secs: 180 });
  await openConsole(page, lang);
  const seconds = page.getByRole('combobox', { name: t('slide_delay') });
  for (const [n, key] of [[1, 'PageDown'], [2, 'ArrowRight']]) {
    // (The list itself is the system's window: what is left is a select with the focus, clicked.)
    await seconds.dispatchEvent('pointerdown');
    await seconds.focus();
    await page.keyboard.press(key);
    await api.waitState((s) => s.layers.slide.slide_index === n, key);
  }
  await expect(seconds).toHaveValue('180');
  // Reached with Tab, the arrows are its own; a clicker still works.
  await seconds.focus();
  await page.keyboard.press('PageUp');
  await api.waitState((s) => s.layers.slide.slide_index === 1, 'PageUp');
  await expect(seconds).toHaveValue('180');
});

test('Ctrl+Z in a text field and in the song editor stays there; Ctrl+U never fires behind a dialog', async ({ page, api, lang }) => {
  await api.addSongs('Amazing Grace', 'Песен 01');
  // Even when the operator gives Undo in the service Ctrl+Z itself.
  await api.patchSettings({ shortcuts: { service_undo: ['Ctrl+Z', 'Ctrl+U'], undo_live: ['', ''] } });
  await openConsole(page, lang);
  const search = page.locator('.library-panel input').first();
  await search.fill('аб');
  await page.keyboard.press('Control+Z');
  await page.waitForTimeout(200);
  await expect(rows(page)).toHaveCount(2);
  await page.keyboard.press('Control+U');
  await expect(rows(page)).toHaveCount(1);
  await search.fill('');

  // The song editor is open: neither key reaches the service.
  await page.locator('.library-panel .compact-row', { hasText: 'Песен 02' }).click({ button: 'right' });
  await page.locator('.ow-menu [role="menuitem"]').filter({ hasText: lang === 'bg' ? /Редактирай/ : /Edit/ }).first().click();
  await expect(page.locator('.ow-dialog')).toBeVisible();
  await page.keyboard.press('Control+U');
  await page.keyboard.press('Control+Z');
  await page.waitForTimeout(200);
  expect((await api.state()).service).toHaveLength(1);
  expect(page.url()).toContain('/control');
});

test('the star goes out when undo leads back to the saved service', async ({ page, api, lang }) => {
  await api.addSongs('Amazing Grace');
  await api.post('/api/service/mark-saved');
  await openConsole(page, lang);
  await expect(star(page)).toHaveCount(0);
  await api.put('/api/service/0/notes', { notes: 'x' });
  await expect(star(page)).toBeVisible();
  await page.keyboard.press('Control+U');
  await expect(star(page)).toHaveCount(0);
  await page.keyboard.press('Control+Shift+U');
  await expect(star(page)).toBeVisible();
});

test('the service header fits, also with twelve items and a linked plan', async ({ page, api, lang, t }, ti) => {
  await page.route('**/api/pco/status', async (route) => {
    const r = await route.fetch();
    await route.fulfill({ response: r, json: { ...(await r.json()), linked_plan: { title: 'План' } } });
  });
  for (let i = 0; i < 12; i++) await api.addSongs('Песен 01');
  await openConsole(page, lang);
  await expect(page.locator('.service-panel').getByTitle(new RegExp(t('resync_pco')))).toBeVisible();
  for (const layout of ['classic', 'show']) {
    await page.evaluate((l) => localStorage.setItem('ow_console_layout', l), layout);
    await page.reload();
    await expect(rows(page)).toHaveCount(12);
    expect(await clippedIn(page, '.service-panel')).toEqual([]);
    const over = await page.locator('.service-head').evaluate((el) => el.scrollWidth - el.clientWidth);
    expect(over).toBeLessThanOrEqual(1);
    await evidence(page, ti, `service-head-${layout}`);
  }
});

test('templates: save, start from one (asked first, unsaved, undoable), rename, delete', async ({ page, api, lang, t }, ti) => {
  const name = `Неделя ${ti.project.name}`;
  await api.addSongs('Amazing Grace', 'Велик е Бог');
  await api.put('/api/service/1/notes', { notes: 'Тихо' });
  await openConsole(page, lang);

  const save = async () => {
    await (await openMenu(page, 0)).getByRole('menuitem', { name: t('tpl_save') }).click();
    const box = page.locator('.template-save');
    await expect(box.locator('input')).toBeFocused();
    await box.locator('input').fill(name);
    await evidence(page, ti, 'template-save');
    expect(await clippedIn(page, '.template-save')).toEqual([]);
    await page.keyboard.press('Enter');
    return box;
  };
  await expect(await save()).toHaveCount(0);
  await expect(star(page)).toBeVisible();
  // The same name again: asked, and "no" keeps the dialog.
  const box = await save();
  await answer(page, false);
  await expect(box).toBeVisible();
  await box.locator('input').press('Enter');
  await answer(page, true);
  await expect(box).toHaveCount(0);

  await api.post('/api/service/clear');
  await api.addSongs('Песен 01');
  await expect(rows(page)).toHaveText(['Песен 01']);
  const start = async () => {
    const menu = await openMenu(page, 0);
    await menu.getByRole('menuitem', { name: t('tpl_new') }).click();
    await evidence(page, ti, 'template-menu');
    await menu.getByRole('menuitem', { name }).click();
  };
  await start();
  await answer(page, false);
  await expect(rows(page)).toHaveText(['Песен 01']);
  await start();
  await answer(page, true);
  await expect(rows(page)).toHaveText(['Amazing Grace', 'Велик е Бог']);
  await expect(star(page)).toBeVisible();
  expect((await api.state()).service[1].notes).toBe('Тихо');
  await page.keyboard.press('Control+U');
  await expect(rows(page)).toHaveText(['Песен 01']);

  const menu = await openMenu(page, 0);
  await menu.getByRole('menuitem', { name: t('tpl_new') }).click();
  await menu.getByRole('menuitem', { name: t('tpl_manage') }).click();
  const manage = page.locator('.template-manage');
  await manage.getByRole('button', { name: t('tpl_rename') }).click();
  await manage.locator('input').fill(`${name} 2/../x`);
  await evidence(page, ti, 'template-rename');
  await manage.locator('input').press('Enter');
  await expect(manage.locator('.tpl-name')).toHaveText(`${name} 2 .. x`);
  await evidence(page, ti, 'template-manage');
  expect(await clippedIn(page, '.template-manage')).toEqual([]);
  await manage.getByRole('button', { name: t('tpl_delete') }).click();
  await answer(page, true);
  await expect(manage.locator('.tpl-name')).toHaveCount(0);
});
