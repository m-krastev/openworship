// Whatever is done with a service item is done with that item, also when a phone or another console
// moved it or took it out meanwhile.
import { test, expect, openConsole, clippedIn, evidence } from './helpers.js';

test.beforeEach(({}, ti) => test.skip(!ti.project.name.endsWith('1280'), 'behaviour: once per language'));

const SONGS = ['Amazing Grace', 'Велик е Бог', 'Песен 01'];
const titles = (s) => s.service.map((i) => i.title);
const row = (page, title) => page.locator('.service-panel .service-item-row', { hasText: title });
const byId = (id) => `id:${encodeURIComponent(id)}`;

async function start(page, api, lang) {
  const { service } = await api.addSongs(...SONGS);
  await openConsole(page, lang);
  await expect(row(page, SONGS[2])).toBeVisible();
  return service;
}

test('the menu is about its item: the right song goes live, moves, and a gone one takes the menu along', async ({ page, api, lang, t }) => {
  const service = await start(page, api, lang);
  const [first, second, third] = titles(await api.state());
  await row(page, second).click({ button: 'right' });
  await api.post('/api/service/move', { from: service[1].id, to: 0 });
  await expect(page.locator('.service-panel .service-item-row').first()).toContainText(second);
  await expect(page.getByRole('menuitem', { name: t('move_up') })).toBeDisabled();
  await page.getByRole('menuitem', { name: t('send_live') }).click();
  await api.waitState((s) => s.layers.slide?.item?.id === service[1].id, 'the song of the menu');

  await row(page, first).click({ button: 'right' });
  await api.post('/api/service/move', { from: service[0].id, to: 0 });
  await expect(page.locator('.service-panel .service-item-row').first()).toContainText(first);
  await page.getByRole('menuitem', { name: t('move_down') }).click();
  await api.waitState((s) => titles(s).join() === [second, first, third].join(), 'one place down');

  await row(page, third).click({ button: 'right' });
  await expect(page.getByRole('menuitem', { name: t('send_live') })).toBeVisible();
  await api.post(`/api/service/remove/${byId(service[2].id)}`);
  await expect(page.getByRole('menuitem', { name: t('send_live') })).toHaveCount(0);
});

test('the selected item stays selected where it goes, and none when it is gone', async ({ page, api, lang, t }) => {
  const service = await start(page, api, lang);
  const [first, second] = titles(await api.state());
  await row(page, first).click();
  await expect(row(page, first)).toHaveClass(/selected/);
  await api.post('/api/service/move', { from: service[0].id, to: 2 });
  await expect(page.locator('.service-panel .service-item-row').last()).toContainText(first);
  await expect(row(page, first)).toHaveClass(/selected/);
  await expect(page.locator('.service-item-row.selected')).toHaveCount(1);
  await page.locator('.service-panel').getByTitle(t('move_up')).click();
  await api.waitState((s) => titles(s)[1] === first, 'the selected one, one up');
  await expect(row(page, first)).toHaveClass(/selected/);
  await api.post(`/api/service/remove/${byId(service[0].id)}`);
  await expect(page.locator('.service-item-row.selected')).toHaveCount(0);
  expect(titles(await api.state())).toContain(second);
});

test('a note and a theme go to the item they were opened for', async ({ page, api, lang, t }) => {
  const service = await start(page, api, lang);
  const second = service[1].title;
  await row(page, second).click({ button: 'right' });
  await page.getByRole('menuitem', { name: t('edit_note') }).click();
  await page.getByRole('dialog').getByRole('textbox').fill('само за нея');
  await api.post('/api/service/move', { from: service[1].id, to: 0 });
  await page.getByRole('dialog').getByRole('button', { name: t('save'), exact: true }).click();
  const noted = await api.waitState((s) => s.service.some((i) => i.notes), 'the note');
  expect(noted.service.filter((i) => i.notes).map((i) => i.title)).toEqual([second]);

  await row(page, second).click({ button: 'right' });
  await page.getByRole('menuitem', { name: `${t('change_item_theme')}…` }).click();
  const names = await page.getByRole('dialog').getByRole('combobox').locator('option').evaluateAll((all) => all.map((o) => o.value).filter(Boolean));
  await page.getByRole('dialog').getByRole('combobox').selectOption(names.at(-1));
  await api.post('/api/service/move', { from: service[1].id, to: 2 });
  await page.getByRole('dialog').getByRole('button').last().click();
  const themed = await api.waitState((s) => s.service.some((i) => i.theme_name === names.at(-1)), 'the theme');
  expect(themed.service.filter((i) => i.theme_name === names.at(-1)).map((i) => i.title)).toContain(second);
});

test('the song editor says when saving changes the screen, and Escape is the question’s', async ({ page, api, lang, t }, ti) => {
  await start(page, api, lang);
  await api.goLive(0);
  const song = (await api.state()).service[0];
  await api.patchSettings({ update_service_on_song_edit: true });
  const list = page.locator('.compact-row, .song-row', { hasText: song.title }).first();
  await list.click({ button: 'right' });
  await page.getByRole('menuitem', { name: t('edit_song') }).first().click();
  const editor = page.getByRole('dialog').first();
  const save = (key) => editor.getByRole('button', { name: t(key), exact: true });
  await expect(save('save_show')).toBeVisible();
  expect(await clippedIn(page, '.ow-dialog')).toEqual([]);
  await evidence(page, ti, 'song-editor-live');
  await api.mask('black');
  await expect(save('save')).toBeVisible();

  // The explanation is open and Ctrl+S brings a question: one Escape closes the question.
  await editor.getByLabel(t('verse_order')).first().fill('v99');
  await editor.locator('.ed-tabs button', { hasText: t('song_tab_arrangements') }).click();
  await editor.locator('.ow-info').first().click();
  await expect(page.locator('.ow-info-text')).toBeVisible();
  await page.keyboard.press('Control+S');
  await expect(page.locator('.ow-dialog-backdrop')).toHaveCount(2);
  await expect(page.locator('.ow-info-text')).toHaveCount(0);
  await page.keyboard.press('Escape');
  await expect(page.locator('.ow-dialog-backdrop')).toHaveCount(1);
});

test('the seconds of the loop leave the keys to Live', async ({ page, api, lang, t }) => {
  await start(page, api, lang);
  await api.goLive(0);
  await page.locator('.live-panel').getByTitle(t('auto_loop_hint')).first().click();
  const seconds = page.locator('.live-panel select');
  await seconds.selectOption({ index: 0 });
  expect(await page.evaluate(() => document.activeElement?.tagName)).not.toBe('SELECT');
});
