// Undo and redo of the service list (never of what is live), and service templates.
import { test, expect, answer, openConsole, openMenu, clippedIn, evidence } from './helpers.js';

test.beforeEach(({}, ti) => test.skip(!ti.project.name.endsWith('1280'), 'behaviour: once per language'));

const rows = (page) => page.locator('.service-panel .service-item-row .svc-title');
const undoBtn = (page, t) => page.locator('.service-panel').getByRole('button', { name: t('service_undo') });
const redoBtn = (page, t) => page.locator('.service-panel').getByRole('button', { name: t('service_redo') });
const star = (page) => page.locator('.service-head strong');

test('undo and redo change the list, never the live slide, and the live mark stays right', async ({ page, api, lang, t }, ti) => {
  await api.addSongs('Amazing Grace', 'Велик е Бог', 'Песен 01');
  await api.goLive(1, 2);
  const live = (await api.state()).layers.slide;
  await openConsole(page, lang);
  const marked = page.locator('.service-panel .service-item-row.active-service .svc-title');
  await expect(marked).toHaveText('Велик е Бог');
  await expect(redoBtn(page, t)).toBeDisabled();

  // A phone takes the live item out; the console brings it back.
  await api.post('/api/service/remove/1');
  await expect(rows(page)).toHaveText(['Amazing Grace', 'Песен 01']);
  await expect(marked).toHaveCount(0);
  await expect(undoBtn(page, t)).toHaveAttribute('title', new RegExp(lang === 'bg' ? '^Отмени: премахване на „Велик е Бог“ \\(' : '^Undo: remove “Велик е Бог” \\('));
  await undoBtn(page, t).click();
  await expect(rows(page)).toHaveText(['Amazing Grace', 'Велик е Бог', 'Песен 01']);
  await expect(marked).toHaveText('Велик е Бог');
  await expect(redoBtn(page, t)).toHaveAttribute('title', /Велик е Бог/);
  await redoBtn(page, t).click();
  await expect(rows(page)).toHaveCount(2);
  await page.keyboard.press('Control+U');
  await expect(rows(page)).toHaveCount(3);

  // Another item moves over the live one: the mark stays on its item, there and back. The
  // selected row stays the same item too.
  await rows(page).nth(0).click();
  await page.locator('.service-panel').getByTitle(t('move_bottom')).click();
  await expect(rows(page)).toHaveText(['Велик е Бог', 'Песен 01', 'Amazing Grace']);
  await expect(marked).toHaveText('Велик е Бог');
  await page.keyboard.press('Control+U');
  await expect(rows(page)).toHaveText(['Amazing Grace', 'Велик е Бог', 'Песен 01']);
  await expect(marked).toHaveText('Велик е Бог');
  await expect(page.locator('.service-item-row.selected .svc-title')).toHaveText('Amazing Grace');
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
  await expect(star(page)).not.toContainText('*');
  await api.put('/api/service/0/notes', { notes: 'x' });
  await expect(star(page)).toContainText('*');
  await page.keyboard.press('Control+U');
  await expect(star(page)).not.toContainText('*');
  await page.keyboard.press('Control+Shift+U');
  await expect(star(page)).toContainText('*');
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
    await expect(undoBtn(page, t)).toBeVisible();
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
  await expect(star(page)).toContainText('*');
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
  await expect(star(page)).toContainText('*');
  expect((await api.state()).service[1].notes).toBe('Тихо');
  await undoBtn(page, t).click();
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
