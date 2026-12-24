// OpenLP service files: save the service as .osz from the console, open it again, and a song the
// library doesn't have comes back into the library from the file (OpenLP does the same).
import { test, expect, openConsole, dataDir } from './helpers.js';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';

test.beforeEach(({}, ti) => test.skip(!ti.project.name.endsWith('1280'), 'behaviour: once per language'));

test('.osz: save with Ctrl+S, open with Ctrl+O, the service comes back the same', async ({ page, api, lang }, ti) => {
  page.on('dialog', (d) => d.accept());
  // A song, a custom slide and a Bible passage, with a note on the song.
  await api.addSongs('Велик е Бог');
  const custom = await api.get(`/api/custom/${(await api.get('/api/custom?q='))[0].id}`);
  await api.post('/api/service/add', custom);
  const bible = (await api.get('/api/bibles'))[0];
  const passage = await api.get(`/api/bibles/${encodeURIComponent(bible.id)}/lookup?ref=${encodeURIComponent('Псалми 23:1-3')}`);
  await api.post('/api/service/add', passage.item ?? passage);
  await api.put('/api/service/0/notes', { notes: 'Две минути пауза след песента' });
  const before = await api.state();
  expect(before.service.map((i) => i.kind)).toEqual(['song', 'custom', 'bible']);

  await openConsole(page, lang);
  const [download] = await Promise.all([page.waitForEvent('download'), page.keyboard.press('Control+S')]);
  expect(download.suggestedFilename()).toMatch(/\.osz$/);
  const file = ti.outputPath('service.osz');
  await download.saveAs(file);
  // OpenLP reads service_data.osj from the zip.
  let osj = null;
  try {
    osj = JSON.parse(execFileSync('unzip', ['-p', file, 'service_data.osj'], { encoding: 'utf8' }));
  } catch {
    // No unzip on this machine: the round trip below still checks the file.
  }
  if (osj) {
    expect(osj[0].openlp_core).toBeTruthy();
    expect(osj.slice(1).map((x) => x.serviceitem.header.name)).toEqual(['songs', 'custom', 'bibles']);
  }

  await api.post('/api/service/clear');
  await expect(page.locator('.service-panel .service-item-row')).toHaveCount(0);
  const [chooser] = await Promise.all([page.waitForEvent('filechooser'), page.keyboard.press('Control+O')]);
  await chooser.setFiles(file);
  await expect(page.locator('.service-panel .service-item-row')).toHaveCount(3);
  const after = await api.state();
  const shape = (st) => st.service.map((i) => [i.kind, i.title, i.slides.map((s) => s.text)]);
  expect(shape(after)).toEqual(shape(before));
  expect(after.service[0].notes).toBe('Две минути пауза след песента');
});

test('.osz with a song the library doesn\'t have: the song is added to the library', async ({ page, api, lang }, ti) => {
  page.on('dialog', (d) => d.accept());
  // A song only for this test: export it in a service, delete it, open the service again.
  const title = `Само във файла ${lang}`;
  const created = await api.post('/api/songs', {
    title, alternate_title: '', verse_order: '', copyright: '', ccli_number: '', theme_name: '', comments: '',
    verses: [{ verse_type: 'v', label: '1', raw_text: 'Ред от файла' }], authors: ['Тест Автор'], author_types: [''], songbooks: [], topics: [], arrangements: []
  });
  const id = created.id ?? created.song_id ?? (await api.get('/api/songs?q=&limit=500')).find((s) => s.title === title).id;
  await api.post('/api/service/add', await api.song(id));
  await openConsole(page, lang);
  const [download] = await Promise.all([page.waitForEvent('download'), page.keyboard.press('Control+S')]);
  const file = ti.outputPath('one-song.osz');
  await download.saveAs(file);
  await api.del(`/api/songs/${id}`);
  await api.post('/api/service/clear');
  await page.reload();
  await expect(page.locator('.library-panel .compact-row', { hasText: title })).toHaveCount(0);

  const [chooser] = await Promise.all([page.waitForEvent('filechooser'), page.keyboard.press('Control+O')]);
  await chooser.setFiles(file);
  await expect(page.locator('.service-panel .service-item-row')).toHaveCount(1);
  await expect(page.locator('.library-panel .compact-row', { hasText: title })).toHaveCount(1);
  const back = (await api.get('/api/songs?q=&limit=500')).find((s) => s.title === title);
  expect((await api.song(back.id)).slides[0].text).toContain('Ред от файла');
  await api.del(`/api/songs/${back.id}`);
});

test('.osz: a video travels inside the file, and one whose file is gone is named', async ({ page, api, lang, t }, ti) => {
  const said = [];
  page.on('dialog', (d) => { said.push(d.message()); d.accept(); });
  const item = (file, title) => ({
    id: `m-${title}`, kind: 'media', title, subtitle: file,
    slides: [{ id: 's1', tag: '▶', openlp_key: null, section_type: 'other', text: '', raw_text: '', footer: null, verse_ref: null, bible_meta: null }],
    notes: '', theme_name: null, source_id: null, authors: null, copyright: null, ccli_number: null, media_path: file, macro_id: null
  });
  const video = path.join(dataDir(), '..', `Поздрав ${ti.project.name}.mp4`);
  const bytes = Buffer.from(`not a real video, ${ti.project.name}`);
  fs.writeFileSync(video, bytes);
  await api.post('/api/service/add', item(video, path.basename(video)));
  await api.post('/api/service/add', item('/nowhere/Липсва.mp4', 'Липсва.mp4'));

  await openConsole(page, lang);
  const [download] = await Promise.all([page.waitForEvent('download'), page.keyboard.press('Control+S')]);
  const file = ti.outputPath('video.osz');
  await download.saveAs(file);
  await expect.poll(() => said).toEqual([`${t('osz_media_skipped')}\n\nЛипсва.mp4`]);

  // As on another computer: the video isn't where it was.
  fs.renameSync(video, `${video}.moved`);
  await api.post('/api/service/clear');
  const [chooser] = await Promise.all([page.waitForEvent('filechooser'), page.keyboard.press('Control+O')]);
  await chooser.setFiles(file);
  const rows = page.locator('.service-panel .service-item-row');
  await expect(rows).toHaveCount(1);
  await expect(rows.first()).toContainText(path.basename(video));
  const back = (await api.state()).service[0];
  expect([back.kind, back.title]).toEqual(['media', path.basename(video)]);
  expect(back.media_path).not.toBe(video);
  expect(fs.readFileSync(back.media_path).equals(bytes)).toBe(true);
  expect(said).toHaveLength(1);
});
