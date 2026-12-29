// The library through the console, as an operator does it: songs, custom slides and themes
// created, edited and deleted; a Bible passage looked up and shown. The editors are checked for
// cut-off text in both languages and sizes.
import { test, expect, answer, openConsole, clippedIn, evidence, openMenu } from './helpers.js';

const behaviourOnly = (ti) => test.skip(!ti.project.name.endsWith('1280'), 'behaviour: once per language');

test.beforeEach(async ({ page }) => {
  // Name prompts: the suggested name.
  page.on('dialog', (d) => d.accept(d.defaultValue()));
});

test('song: create, edit, delete', async ({ page, api, lang, t }, ti) => {
  await openConsole(page, lang);
  await page.locator('.library-panel .lib-toolbar .icon-btn').first().click(); // New song
  const ed = page.locator('.ed-window');
  await expect(ed).toBeVisible();
  expect(await clippedIn(page, '.ed-window')).toEqual([]);
  await evidence(page, ti, 'song-editor');
  if (ti.project.name.endsWith('1280')) await expect(ed).toHaveScreenshot('song-editor.png');
  behaviourOnly(ti);

  const title = `E2E песен ${lang}`;
  await ed.locator('.field input').first().fill(title);
  await ed.locator('.verse-box textarea').first().fill('Първи ред\nВтори ред');
  await ed.locator('.add-row .btn-sm').nth(1).click(); // + Chorus
  await ed.locator('.verse-box textarea').nth(1).fill('Припев ред');
  await ed.locator('.field input').nth(1).fill('v1 c1 v1');
  await ed.locator('.btn-sm.primary').click();
  await expect(ed).toBeHidden();
  const row = page.locator('.library-panel .compact-row', { hasText: title });
  await expect(row).toBeVisible();
  const created = (await api.get('/api/songs?q=&limit=500')).find((s) => s.title === title);
  expect(created.verse_order.toLowerCase()).toBe('v1 c1 v1');
  const item = await api.song(created.id);
  expect(item.slides.map((s) => s.tag)).toEqual(['V1', 'C1', 'V1']);

  // Edit: a double-click... no: select, then the Edit button.
  await row.click();
  await page.locator('.library-panel .lib-toolbar .icon-btn').nth(1).click();
  await expect(ed.locator('.field input').first()).toHaveValue(title);
  await ed.locator('.verse-box textarea').first().fill('Първи ред, нов\nВтори ред');
  await ed.locator('.btn-sm.primary').click();
  await expect(ed).toBeHidden();
  expect((await api.song(created.id)).slides[0].text).toContain('Първи ред, нов');

  // Delete: "Cancel" keeps it and has the focus, so a stray Enter or Space deletes nothing.
  await row.click();
  await page.locator('.library-panel .lib-toolbar .icon-btn').nth(2).click();
  await expect(page.locator('.ow-ask')).toContainText(title);
  await expect(page.locator('.ow-ask [data-answer="yes"]')).toHaveText(t('delete_song'));
  await expect(page.locator('.ow-ask [data-answer="no"]')).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.locator('.ow-ask')).toHaveCount(0);
  await expect(row).toHaveCount(1);
  await page.locator('.library-panel .lib-toolbar .icon-btn').nth(2).click();
  await answer(page);
  await expect(row).toHaveCount(0);
  expect((await api.get('/api/songs?q=&limit=500')).some((s) => s.title === title)).toBe(false);
});

test('custom slide: create, edit, delete', async ({ page, api, lang, t }, ti) => {
  behaviourOnly(ti);
  await openConsole(page, lang);
  await page.locator('.library-panel .tabs button').nth(2).click();
  await page.locator('.library-panel .btn.primary.full').click();
  const title = `E2E слайд ${lang}`;
  await page.locator('.library-panel input[placeholder]').first().fill(title);
  await page.locator('.library-panel textarea').fill('Първи слайд\n\nВтори слайд');
  expect(await clippedIn(page, '.library-panel')).toEqual([]);
  await page.locator('.library-panel .row-gap.end .btn.primary').click();
  const row = page.locator('.library-panel .list-row', { hasText: title });
  await expect(row).toBeVisible();
  await expect(row.locator('.row-sub')).toContainText('2');
  // Saving puts it in the Preview.
  await api.waitState((s) => s.preview?.item?.title === title, 'custom slide previewed');

  await row.locator('.icon-btn').first().click(); // edit
  await page.locator('.library-panel textarea').fill('Само един слайд');
  await page.locator('.library-panel .row-gap.end .btn.primary').click();
  await expect(row.locator('.row-sub')).toContainText('1');

  await row.click({ button: 'right' });
  await page.locator('.ctx-menu .danger-item').click();
  await answer(page);
  await expect(row).toHaveCount(0);
  expect((await api.get('/api/custom?q=')).some((c) => c.title === title)).toBe(false);
});

test('theme: create, edit, duplicate, set as default', async ({ page, api, lang, t }, ti) => {
  await openConsole(page, lang);
  await expect(page.locator('.themes-panel')).toHaveCount(0);
  await (await openMenu(page, 3)).locator('button', { hasText: t('theme_settings') }).click();
  const panel = page.locator('.dlg-window .themes-panel');
  await panel.locator('.deck-head .icon-btn').first().click(); // New theme
  const win = page.locator('.th-window');
  await expect(win).toBeVisible();
  // The editor takes the place of Settings, and gives it back when it closes.
  await expect(page.locator('.dlg-window')).toHaveCount(0);
  expect(await clippedIn(page, '.th-window')).toEqual([]);
  await evidence(page, ti, 'theme-editor');
  behaviourOnly(ti);

  const name = `E2E тема ${lang}`;
  await win.locator('.field input').first().fill(name);
  await win.locator('.btn-sm.primary').click();
  await expect(win).toBeHidden();
  const row = panel.locator('.theme-row', { hasText: name }).filter({ hasNotText: t('copy_suffix') });
  await expect(row).toBeVisible();
  // A new theme is a gradient: its swatch is the gradient's colour, not black.
  const swatch = await row.locator('.theme-thumb').evaluate((el) => getComputedStyle(el).backgroundColor);
  expect(swatch).not.toBe('rgb(0, 0, 0)');

  // Edit: bigger text, saved to the theme file.
  await row.dblclick();
  await expect(win).toBeVisible();
  await win.locator('input[type="number"]').first().fill('90');
  await win.locator('.btn-sm.primary').click();
  await expect(win).toBeHidden();
  expect((await api.get(`/api/themes/${encodeURIComponent(name)}`)).font_main_size).toBe(90);

  // Duplicate and default.
  await row.click();
  await panel.locator(`.deck-head .icon-btn[title="${t('duplicate_theme')}"]`).click();
  await expect(panel.locator('.theme-row', { hasText: name })).toHaveCount(2);
  await row.click();
  await panel.locator(`.deck-head .icon-btn[title="${t('set_default_theme')}"]`).click();
  await expect(row.locator('.default-tag')).toBeVisible();
  await expect.poll(async () => (await api.settings()).default_theme).toBe(name);

  // Delete (OpenLP's Delete Theme): the default theme can't be deleted, the copy can.
  const del = panel.locator('.deck-head .theme-delete');
  await expect(del).toBeDisabled();
  const copy = panel.locator('.theme-row', { hasText: t('copy_suffix') }).filter({ hasText: name });
  await copy.click();
  await del.click();
  await answer(page);
  await expect(copy).toHaveCount(0);
  expect((await api.get('/api/themes')).some((th) => th.name.startsWith(name) && th.name !== name)).toBe(false);
  // A theme a song uses is refused, with the reason.
  const song = (await api.get('/api/songs?q=&limit=500')).find((x) => x.title === 'Песен 08');
  const ed = await api.get(`/api/songs/${song.id}/edit`);
  await api.put(`/api/songs/${song.id}`, { ...ed, theme_name: 'Синя тема' });
  const alerts = [];
  page.removeAllListeners('dialog');
  page.on('dialog', (d) => { if (d.type() === 'alert') alerts.push(d.message()); d.accept(); });
  await panel.locator('.theme-row', { hasText: 'Синя тема' }).click();
  await del.click();
  await answer(page);
  await expect.poll(() => alerts.length).toBe(1);
  // One that can't be read is said, and leaves nothing open behind it.
  const file = '**/api/themes/' + encodeURIComponent('Синя тема');
  await page.route(file, (r) => r.fulfill({ status: 500, body: 'x' }));
  await panel.locator('.theme-row', { hasText: 'Синя тема' }).dblclick();
  await expect.poll(() => alerts.at(-1)).toContain(t('edit_theme'));
  await page.unroute(file);
  await panel.locator('.theme-row', { hasText: 'Синя тема' }).dblclick();
  await expect(win).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(win).toBeHidden();
  expect(alerts[0]).toContain(t('theme_in_use_songs').replace('{n}', '1'));
  await expect(panel.locator('.theme-row', { hasText: 'Синя тема' })).toHaveCount(1);
  await api.put(`/api/songs/${song.id}`, { ...ed, theme_name: '' });
  await api.post('/api/themes/default', { theme_name: 'Default' });
});

test('Bible: look up a passage, preview, live, add to the service', async ({ page, api, lang }, ti) => {
  behaviourOnly(ti);
  await openConsole(page, lang);
  await page.locator('.library-panel .tabs button').nth(1).click();
  const input = page.locator('.library-panel input[type="search"]');
  await input.fill('Йоан 3:16-17');
  await input.press('Enter');
  await expect(page.locator('.library-panel .verse-list-row')).toHaveCount(2);
  expect(await clippedIn(page, '.library-panel')).toEqual([]);
  await page.locator('.library-panel .verse-list-row').first().click();
  await page.locator('.library-panel .verse-list-row').nth(1).click({ modifiers: ['Shift'] });
  const tb = page.locator('.library-panel .lib-toolbar').last();
  await tb.locator('.icon-btn').nth(0).click(); // Preview
  await api.waitState((s) => s.preview?.item?.slides?.length >= 1 && /16/.test(JSON.stringify(s.preview.item.slides)), 'passage previewed');
  await tb.locator('.icon-btn').nth(1).click(); // Live
  const st = await api.waitState((s) => s.layers.slide.item?.kind === 'bible' || /Йоан/.test(s.layers.slide.item?.title || ''), 'passage live');
  expect(JSON.stringify(st.layers.slide.item.slides)).toContain('възлюби света');
  await tb.locator('.icon-btn').nth(2).click(); // Add to service
  await api.waitState((s) => s.service.length === 1, 'passage in the service');
  // A reference that doesn't exist says so instead of failing silently.
  await input.fill('Йоан 99:1');
  await input.press('Enter');
  await expect(page.locator('.library-panel .hint').first()).toBeVisible();
});

test('media: an empty library is asked for once, not again and again', async ({ page, lang, t }, ti) => {
  behaviourOnly(ti);
  let asked = 0;
  await page.route('**/api/media', (route) => {
    asked++;
    return route.fulfill({ json: { folders: [], items: [] } });
  });
  await openConsole(page, lang);
  await page.getByTitle(t('media_tab'), { exact: true }).first().click();
  await page.getByRole('button', { name: t('media_kind_video'), exact: true }).click();
  await expect(page.getByText(t('media_empty'))).toBeVisible();
  await page.waitForTimeout(700);
  expect(asked).toBeLessThanOrEqual(2); // once more when the tab is entered by the button
  expect(asked).toBeGreaterThan(0);
});

test('song editor: a song that cannot be read says so, and the shortcuts work after it', async ({ page, api, lang, t }, ti) => {
  behaviourOnly(ti);
  await page.route('**/api/songs/*/edit', (route) => route.fulfill({ status: 500, body: 'database is locked' }));
  await openConsole(page, lang);
  await page.locator('.library-panel .compact-row').first().click();
  await page.locator('.library-panel .lib-toolbar .icon-btn').nth(1).click();
  const dialog = page.locator('.ow-dialog');
  await expect(dialog.getByRole('alert')).toContainText('database is locked');
  expect(await clippedIn(page, '.ow-dialog')).toEqual([]);
  await evidence(page, ti, 'song-editor-unreadable');
  await dialog.getByRole('button', { name: t('close') }).last().click();
  await expect(dialog).toHaveCount(0);
  await page.locator('body').press('F7'); // Alerts
  await expect(dialog).toHaveCount(1);
});
