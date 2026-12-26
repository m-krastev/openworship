// The Media tab's video list: OpenLP's folders, and thumbnails of the videos on screen.
import { test, expect, openConsole, answer, clippedIn, dataDir, evidence, pickFile } from './helpers.js';
import fs from 'node:fs';
import path from 'node:path';

/** A small real video of one colour (YUV4MPEG2, which mpv knows by what is in it). */
function film(name, [y, u, v], frames = 20) {
  const [w, h] = [64, 36];
  const one = Buffer.concat([Buffer.from('FRAME\n'), Buffer.alloc(w * h, y), Buffer.alloc((w * h) / 4, u), Buffer.alloc((w * h) / 4, v)]);
  const file = path.join(dataDir(), '..', name);
  fs.writeFileSync(file, Buffer.concat([Buffer.from(`YUV4MPEG2 W${w} H${h} F10:1 Ip A1:1 C420jpeg\n`), ...Array(frames).fill(one)]));
  return file;
}

async function emptyLibrary(api) {
  const { folders, items } = await api.get('/api/media');
  await api.post('/api/media/delete', { ids: items.map((i) => i.id) });
  for (const f of folders) await api.del(`/api/media/folders/${f.id}`).catch(() => {});
}

test.beforeEach(({ api }) => emptyLibrary(api));
test.afterEach(async ({ api }) => {
  await api.post('/api/mpv/stop').catch(() => {});
  await emptyLibrary(api);
});

const row = (page, text) => page.locator('.library-panel .lib-row', { hasText: text });

test('media folders: make, fill, search, rename and delete', async ({ page, api, lang, t }, info) => {
  await openConsole(page, lang);
  await page.getByTitle(t('media_tab'), { exact: true }).first().click();
  await expect(page.locator('.library-panel .lib-list .empty')).toHaveText(t('media_empty'));

  // A new folder; files are added into the one selected.
  const name = lang === 'bg' ? 'Коледа' : 'Christmas';
  page.once('dialog', (d) => d.accept(name));
  await page.getByTitle(t('pic_new_folder'), { exact: true }).click();
  await expect(row(page, name)).toHaveClass(/selected/);
  pickFile([film('angels.mp4', [120, 200, 90]), film('shepherds.mp4', [90, 90, 200])].join('\n'));
  await page.getByTitle(t('media_add_files'), { exact: true }).click();
  await expect(row(page, 'angels.mp4')).toBeVisible();
  await expect(row(page, name).locator('.count')).toHaveText('2');
  const db = await api.get('/api/media');
  expect(db.items.every((i) => i.folder_id === db.folders[0].id)).toBe(true);

  // A folder isn't shown or played, only its files are.
  await row(page, name).click({ button: 'right' });
  const entry = (key) => page.locator('.lib-menu').getByText(t(key), { exact: true });
  await expect(entry('preview')).toBeDisabled();
  await expect(entry('send_live')).toBeDisabled();
  await expect(entry('add_to_service')).toBeEnabled();
  await page.keyboard.press('Escape');

  // Out of the folder with the right click menu, back in by dragging.
  await row(page, 'angels.mp4').click();
  await row(page, 'angels.mp4').click({ button: 'right' });
  await page.locator('.lib-menu').getByText(`— ${t('pic_top_level')} —`).click();
  await expect(row(page, name).locator('.count')).toHaveText('1');
  await row(page, 'angels.mp4').dragTo(row(page, name));
  await expect(row(page, name).locator('.count')).toHaveText('2');

  // Search looks in every folder, and finds a folder's files by its name.
  await api.post('/api/media/add', { paths: [film('welcome.mp4', [180, 128, 128])] });
  await page.reload();
  await page.getByTitle(t('media_tab'), { exact: true }).first().click();
  await expect(row(page, 'welcome.mp4')).toBeVisible();
  await expect(row(page, 'angels.mp4')).toHaveCount(0); // its folder is closed
  const search = page.getByPlaceholder(t('pic_search'), { exact: true });
  await search.fill('angel');
  await expect(page.locator('.library-panel .lib-row')).toHaveCount(1);
  await expect(row(page, 'angels.mp4')).toContainText(`${name} /`);
  await search.fill(name.toLowerCase());
  await expect(page.locator('.library-panel .lib-row')).toHaveCount(2);
  await search.fill('');
  await row(page, name).dblclick();
  await expect(row(page, 'shepherds.mp4')).toBeVisible();
  await evidence(page, info, 'media-folders');
  expect(await clippedIn(page, '.library-panel')).toEqual([]);

  // Rename, then delete with everything in it; the file at the top level stays.
  page.once('dialog', (d) => d.accept('2024'));
  await row(page, name).click({ button: 'right' });
  await page.locator('.lib-menu').getByText(`${t('pic_rename_folder')}…`).click();
  await expect(row(page, '2024')).toBeVisible();
  await row(page, '2024').click();
  await page.keyboard.press('Delete');
  await answer(page);
  await expect(page.locator('.library-panel .lib-row')).toHaveCount(1);
  await expect(row(page, 'welcome.mp4')).toBeVisible();
});

test('media list: a click fills the path, a double click shows it, and the controls play it', async ({ page, api, lang, t }) => {
  const file = film('intro.mp4', [120, 200, 90], 600);
  await api.post('/api/media/add', { paths: [file] });
  await openConsole(page, lang);
  await page.getByTitle(t('media_tab'), { exact: true }).first().click();
  await row(page, 'intro.mp4').click();
  await expect(page.getByPlaceholder(t('media_path'), { exact: true })).toHaveValue(file);
  await row(page, 'intro.mp4').dblclick();
  await api.waitState((s) => s.preview.item?.media_path === file, 'in Preview');
  await row(page, 'intro.mp4').click({ button: 'right' });
  await page.locator('.lib-menu').getByText(t('add_to_service'), { exact: true }).click();
  await api.waitState((s) => s.service[0]?.media_path === file, 'in the service');
});

test('media thumbnails: made for the rows on screen, not while a video plays', async ({ page, api, lang, t }, info) => {
  const long = film('long.mp4', [90, 90, 200], 1200);
  const plays = await api.post('/api/mpv/play', { path: long, loop_file: true, audio_only: false }).then(() => true, () => false);
  test.skip(!plays, 'no mpv');
  await api.waitState((s) => s.mpv.playing, 'playing');

  const paths = Array.from({ length: 60 }, (_, i) => film(`film ${String(i + 1).padStart(2, '0')}.mp4`, [60 + i * 3, 90 + i, 200 - i]));
  await api.post('/api/media/add', { paths });
  await fs.promises.writeFile(path.join(dataDir(), '..', 'broken.mp4'), 'not a film');
  await api.post('/api/media/add', { paths: [path.join(dataDir(), '..', 'broken.mp4')] });
  const asked = [];
  let atOnce = 0;
  let most = 0;
  page.on('request', (r) => { if (r.url().includes('/thumb?v=') && r.resourceType() === 'fetch') { asked.push(r.url()); most = Math.max(most, ++atOnce); } });
  page.on('response', (r) => { if (r.url().includes('/thumb?v=') && r.request().resourceType() === 'fetch') atOnce -= 1; });
  await openConsole(page, lang);
  await page.getByTitle(t('media_tab'), { exact: true }).first().click();
  await expect(row(page, 'film 01.mp4')).toBeVisible();
  await page.waitForTimeout(500);
  expect(asked).toEqual([]);

  await api.post('/api/mpv/stop');
  await expect(row(page, 'film 01.mp4').locator('.thumb img')).toBeVisible();
  await expect(row(page, 'film 03.mp4').locator('.thumb img')).toBeVisible();
  await expect(row(page, 'broken.mp4').locator('.thumb svg')).toBeVisible();
  const visible = await page.locator('.library-panel .lib-list').evaluate((el) => Math.ceil(el.clientHeight / 34) + 1);
  await page.waitForTimeout(1500);
  expect(asked.length).toBeLessThanOrEqual(visible + 1);
  expect(most).toBe(1);
  const width = await row(page, 'film 01.mp4').locator('.thumb img').evaluate((i) => i.naturalWidth);
  expect(width).toBe(160);
  await evidence(page, info, 'media-thumbs');
  // The last ones when they are scrolled to.
  await expect(row(page, 'film 60.mp4').locator('.thumb img')).toHaveCount(0);
  await row(page, 'film 60.mp4').scrollIntoViewIfNeeded();
  await expect(row(page, 'film 60.mp4').locator('.thumb img')).toBeVisible();
});

test('media thumbnails: one that could not be made now is asked for again', async ({ page, api, lang, t }) => {
  await api.post('/api/media/add', { paths: [film('held.mp4', [120, 200, 90])] });
  let asked = 0;
  await page.route('**/api/media/*/thumb?v=*', (route) =>
    ++asked === 1 ? route.fulfill({ status: 503 }) : route.fulfill({ contentType: 'image/svg+xml', body: '<svg xmlns="http://www.w3.org/2000/svg" width="16" height="9"/>' })
  );
  await openConsole(page, lang);
  await page.getByTitle(t('media_tab'), { exact: true }).first().click();
  await expect(row(page, 'held.mp4').locator('.thumb svg')).toBeVisible();
  await expect(row(page, 'held.mp4').locator('.thumb img')).toBeVisible({ timeout: 10000 });
});
