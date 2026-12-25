// The song editor's Audio tab (OpenLP's "Linked Audio"): files are copied into OpenLP's folder
// only when the song is saved, and OpenLP finds them there.
import { test, expect, answer, openConsole, clippedIn, evidence, dataDir, pickFile } from './helpers.js';
import { DatabaseSync } from 'node:sqlite';
import fs from 'node:fs';
import path from 'node:path';

test.beforeEach(({}, ti) => test.skip(!ti.project.name.endsWith('1280'), 'behaviour: once per language'));
test.afterEach(() => {
  pickFile('');
  // Deleting a song leaves its files, and the next test's song may get its id.
  fs.rmSync(path.join(dataDir(), 'songs', 'audio'), { recursive: true, force: true });
});

/** A file outside OpenLP's folder, as if on the operator's desktop. */
function file(name, text = name) {
  const p = path.join(dataDir(), '..', 'music', name);
  fs.mkdirSync(path.dirname(p), { recursive: true });
  fs.writeFileSync(p, text);
  return p;
}
const db = (fn) => {
  const d = new DatabaseSync(path.join(dataDir(), 'songs', 'songs.sqlite'));
  try {
    return fn(d);
  } finally {
    d.close();
  }
};
const rows = (id) => db((d) => d.prepare('SELECT file_path, weight, type FROM media_files WHERE song_id = ? ORDER BY weight').all(id));
const folder = (id) => path.join(dataDir(), 'songs', 'audio', String(id));
const here = (id) => (fs.existsSync(folder(id)) ? fs.readdirSync(folder(id)).sort() : []);

async function newSong(api, title) {
  const { id } = await api.post('/api/songs', { title, authors: [], verse_order: '', verses: [{ verse_type: 'v', label: '1', raw_text: 'Ред' }] });
  return id;
}
async function edit(page, title) {
  await page.locator('.library-panel .compact-row', { hasText: title }).click();
  await page.locator('.library-panel .lib-toolbar .icon-btn').nth(1).click();
  await openTab(page);
}
async function openTab(page) {
  await expect(page.locator('.ed-window')).toBeVisible();
  await page.locator('.ed-tabs button').last().click();
}

test('song audio: added, ordered and removed when the song is saved, not before', async ({ page, api, lang, t }, ti) => {
  const title = `Песен с аудио ${lang}`;
  const id = await newSong(api, title);
  await openConsole(page, lang);
  await edit(page, title);
  const ed = page.locator('.ed-window');
  const names = ed.locator('.file .name');
  await expect(ed.getByText(t('sa_empty'))).toBeVisible();

  const long = 'Инструментал на песента с едно наистина много дълго име на файла, запис от репетицията.mp3';
  pickFile([file(long), file('Втори.mp3')].join('\n'));
  await ed.locator('.sa-pick').click();
  await expect(names).toHaveText([long, 'Втори.mp3']);
  expect(await clippedIn(page, '.ed-window')).toEqual([]);
  await evidence(page, ti, 'song-audio');

  // Cancel: nothing copied, nothing linked.
  await ed.getByRole('button', { name: t('cancel') }).click();
  await answer(page);
  await expect(ed).toBeHidden();
  expect(rows(id)).toEqual([]);
  expect(here(id)).toEqual([]);

  await edit(page, title);
  await expect(names).toHaveCount(0);
  await ed.locator('.sa-pick').click();
  await ed.locator('.file').nth(1).getByTitle(t('move_up')).click();
  await expect(names).toHaveText(['Втори.mp3', long]);
  await ed.locator('.btn-sm.primary').click();
  await expect(ed).toBeHidden();
  expect(here(id)).toEqual(['Втори.mp3', long].sort());
  expect(rows(id).map((r) => [JSON.parse(r.file_path).parts, r.weight, r.type])).toEqual([
    [['songs', 'audio', String(id), 'Втори.mp3'], 0, 'audio'],
    [['songs', 'audio', String(id), long], 1, 'audio']
  ]);
  // What Save put in the Preview plays them, in that order.
  const st = await api.waitState((s) => s.preview.item?.source_id === id && s.preview.item.background_audio.length === 2, 'audio in the preview');
  expect(st.preview.item.background_audio.map((p) => path.basename(p))).toEqual(['Втори.mp3', long]);

  await edit(page, title);
  await ed.locator('.file').first().getByTitle(t('sa_remove')).click();
  await expect(ed.locator('.sa-removed')).toBeVisible();
  expect(here(id)).toHaveLength(2);
  await ed.locator('.btn-sm.primary').click();
  await expect(ed).toBeHidden();
  expect(here(id)).toEqual([long]);
  expect(fs.existsSync(path.join(dataDir(), '..', 'music', 'Втори.mp3'))).toBe(true);
  await api.del(`/api/songs/${id}`);
});

test('song audio: a new song is saved, and added once, when a file is gone', async ({ page, api, lang, t }, ti) => {
  await openConsole(page, lang);
  await page.locator('.library-panel .lib-toolbar .icon-btn').first().click();
  const ed = page.locator('.ed-window');
  const title = `Нова с аудио ${lang}`;
  await ed.locator('.field input').first().fill(title);
  await ed.locator('.verse-box textarea').first().fill('Ред');
  await openTab(page);
  const gone = file('Изчезнал.mp3');
  pickFile([gone, file('Има го.ogg')].join('\n'));
  await ed.locator('.sa-pick').click();
  await expect(ed.locator('.file')).toHaveCount(2);
  fs.rmSync(gone);
  await ed.locator('.btn-sm.primary').click();
  await expect(ed.locator('.ed-err')).toHaveText(t('sa_some_failed'));
  await expect(ed.locator('.file').first()).toContainText(t('sa_why_missing'));
  expect(await clippedIn(page, '.ed-window')).toEqual([]);
  await evidence(page, ti, 'song-audio-failed');
  const mine = async () => (await api.get('/api/songs?q=&limit=500')).filter((s) => s.title === title);
  const [{ id }] = await mine();
  expect(here(id)).toEqual(['Има го.ogg']);

  await ed.locator('.file').first().getByTitle(t('sa_remove')).click();
  await ed.locator('.btn-sm.primary').click();
  await expect(ed).toBeHidden();
  expect(await mine()).toHaveLength(1);
  expect(rows(id)).toHaveLength(1);
  await api.del(`/api/songs/${id}`);
});

test('song audio: a file missing on disk is marked; one from the Media tab is added', async ({ page, api, lang, t }, ti) => {
  const title = `Липсващо аудио ${lang}`;
  const id = await newSong(api, title);
  const lost = { parts: ['songs', 'audio', String(id), 'Стар запис.mp3'], json_meta: { class: 'Path', version: 1 } };
  db((d) => d.prepare("INSERT INTO media_files (song_id, file_path, type, weight, file_hash) VALUES (?, ?, 'audio', 0, 'NONE')").run(id, JSON.stringify(lost)));
  await api.post('/api/media/add', { paths: [file(`От медия ${lang}.mp3`), file('Видео.mp4')] });
  await openConsole(page, lang);
  await edit(page, title);
  const ed = page.locator('.ed-window');
  await expect(ed.locator('.file')).toHaveCount(1);
  await expect(ed.locator('.file')).toContainText(t('sa_missing'));
  await ed.locator('.sa-library').click();
  await expect(ed.locator('.library button', { hasText: 'Видео.mp4' })).toHaveCount(0);
  await ed.locator('.library button', { hasText: `От медия ${lang}.mp3` }).click();
  expect(await clippedIn(page, '.ed-window')).toEqual([]);
  await evidence(page, ti, 'song-audio-library');
  await ed.locator('.btn-sm.primary').click();
  await expect(ed).toBeHidden();
  expect(rows(id)).toHaveLength(2);
  expect(here(id)).toEqual([`От медия ${lang}.mp3`]);
  await api.del(`/api/songs/${id}`);
});

test('song audio: a console on another device sees the list, but cannot browse this computer', async ({ page, api, lang, baseURL }) => {
  const title = `Аудио отдалече ${lang}`;
  const id = await newSong(api, title);
  await api.put(`/api/songs/${id}/audio`, { items: [{ path: file('Тук.mp3') }] });
  // The page under another address, as on another computer; the server answers as usual.
  const away = 'http://church-pc.test';
  await page.route(`${away}/**`, async (route) => {
    const url = route.request().url().replace(away, baseURL);
    await route.fulfill({ response: await route.fetch({ url, headers: { ...route.request().headers(), host: new URL(baseURL).host, origin: baseURL } }) });
  });
  await page.goto(`${away}/control`);
  await edit(page, title);
  const ed = page.locator('.ed-window');
  await expect(ed.locator('.file .name')).toHaveText(['Тук.mp3']);
  await expect(ed.locator('.sa-library')).toBeVisible();
  await expect(ed.locator('.sa-pick')).toHaveCount(0);
  await expect(ed.locator('.sa-remote')).toBeVisible();
  expect(await clippedIn(page, '.ed-window')).toEqual([]);
  await api.del(`/api/songs/${id}`);
});
