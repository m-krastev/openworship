// Music playlists: made and played from the Media tab, going on by themselves on the server, and
// what ends them. With a real mpv that has no picture and no sound (e2e/server.mjs).
import { test, expect, openConsole, clippedIn, evidence, dataDir, answer } from './helpers.js';
import { DatabaseSync } from 'node:sqlite';
import fs from 'node:fs';
import path from 'node:path';

const dir = () => path.join(dataDir(), '..');

/** A silent WAV of `secs` seconds. */
function sound(name, secs) {
  const n = Math.round(8000 * secs);
  const b = Buffer.alloc(44 + n, 0x80);
  b.write('RIFF', 0); b.writeUInt32LE(36 + n, 4); b.write('WAVEfmt ', 8);
  b.writeUInt32LE(16, 16); b.writeUInt16LE(1, 20); b.writeUInt16LE(1, 22);
  b.writeUInt32LE(8000, 24); b.writeUInt32LE(8000, 28); b.writeUInt16LE(1, 32); b.writeUInt16LE(8, 34);
  b.write('data', 36); b.writeUInt32LE(n, 40);
  return file(name, b);
}
function file(name, content) {
  const f = path.join(dir(), name);
  fs.writeFileSync(f, content);
  return f;
}

/** A playlist of these files (in the media library too); its id. */
async function playlist(api, name, files, options = {}) {
  await api.post('/api/media/add', { paths: files });
  const lib = await api.get('/api/media/library');
  const { id } = await api.post('/api/playlists', { name });
  await api.post(`/api/playlists/${id}/tracks`, { media: files.map((f) => lib.find((m) => m.path === f).id) });
  await api.put(`/api/playlists/${id}`, options);
  return id;
}
const title = (st) => st.mpv.playlist?.title;
const place = (st) => st.mpv.playlist && [st.mpv.playlist.title, st.mpv.playlist.position, st.mpv.playlist.count];

test.beforeEach(async ({ api }) => {
  const ok = await api.post('/api/mpv/play', { path: sound('probe.wav', 1), loop_file: false, audio_only: true }).then(() => true, () => false);
  test.skip(!ok, 'no mpv');
  await api.post('/api/mpv/stop');
});
test.afterEach(async ({ api }) => {
  await api.post('/api/mpv/stop').catch(() => {});
  for (const p of await api.get('/api/playlists')) await api.del(`/api/playlists/${p.id}`);
  // The other specs find the media library as it was.
  const db = new DatabaseSync(path.join(dataDir(), 'media', 'media.sqlite'));
  db.exec('PRAGMA busy_timeout = 3000');
  db.prepare('DELETE FROM item WHERE name LIKE ?').run(`${dir()}%`);
  db.close();
});

for (const layout of ['classic', 'show']) {
  test.describe(layout, () => {
    test.use({ layout });
    test('playlists: make one, add music, play, next and previous, reorder, rename, delete', async ({ page, api, lang, t }, ti) => {
      const files = ['Тиха нощ (инструментал, запис от 2019 г.).wav', 'Преди службата 2.wav', 'Преди службата 3.wav'].map((n) => sound(n, 90));
      await api.post('/api/media/add', { paths: files });
      await openConsole(page, lang);
      await page.getByTitle(t('media_tab'), { exact: true }).first().click();
      await page.getByRole('button', { name: t('media_kind_music'), exact: true }).click();
      await expect(page.getByText(t('pl_empty'))).toBeVisible();
      const cut = await page.locator('.media-kinds button span').evaluateAll((all) => all.filter((x) => x.scrollWidth > x.clientWidth).map((x) => x.textContent));
      expect(cut, 'the four kinds are written out').toEqual([]);

      await page.locator('.pl-new').click();
      await page.getByLabel(t('pl_name')).fill('Преди службата');
      await page.keyboard.press('Enter');
      const row = page.locator('.pl-row');
      await expect(row).toHaveCount(1);
      await expect(row.locator('.pl-play')).toBeDisabled();

      await page.locator('.pl-add').click();
      const dialog = page.locator('.ow-dialog');
      // Ticked files stay ticked when the search hides them, and are added in that order.
      for (const f of files) {
        await dialog.locator('input[type=search]').fill(path.basename(f));
        await dialog.locator('.compact-row').getByRole('checkbox').check();
      }
      await dialog.locator('input[type=search]').fill('');
      await expect(dialog.getByRole('checkbox', { checked: true })).toHaveCount(3);
      expect(await clippedIn(page, '.ow-dialog')).toEqual([]);
      await evidence(page, ti, `playlists-add-${layout}`);
      await page.locator('.pl-add-picked').click();
      const tracks = page.locator('.pl-tracks .compact-row');
      await expect(tracks).toHaveCount(3);

      await row.locator('.pl-play').click();
      const bar = page.locator('.live-panel .player-bar');
      await expect(bar.locator('.pb-name').first()).toHaveText(path.basename(files[0]));
      await expect(bar.locator('.pb-place')).toHaveText('1 / 3');
      await expect(bar.locator('.pb-list')).toHaveText('Преди службата');
      await expect(bar.locator('.pb-time').first()).toContainText('/ 01:30');
      expect(await clippedIn(page, '.live-panel')).toEqual([]);
      expect(await clippedIn(page, '.library-panel')).toEqual([]);
      const inside = await bar.evaluate((el) => {
        const b = el.getBoundingClientRect();
        return [...el.querySelectorAll('button, input')].every((x) => x.getBoundingClientRect().right <= b.right);
      });
      expect(inside, 'the buttons fit in the bar').toBe(true);
      await evidence(page, ti, `playlists-playing-${layout}`);

      await bar.locator('.pb-next').click();
      await expect(bar.locator('.pb-place')).toHaveText('2 / 3');
      await expect(tracks.nth(1)).toHaveAttribute('aria-current', 'true');
      await bar.locator('.pb-prev').click();
      await expect(bar.locator('.pb-place')).toHaveText('1 / 3');

      // Moved down while it is heard: it goes on, from its new place.
      // A second in, so that starting over would show (mpv may still correct the time a little).
      await page.waitForTimeout(1000);
      const startedAt = (x) => x.mpv.position_at - x.mpv.position * 1000;
      const heard = await api.state();
      await tracks.first().click();
      await page.getByRole('button', { name: t('pl_down') }).click();
      await expect(bar.locator('.pb-place')).toHaveText('2 / 3');
      const st = await api.state();
      expect(st.mpv.playlist.track).toBe(heard.mpv.playlist.track);
      expect(Math.abs(startedAt(st) - startedAt(heard)), 'it did not start over').toBeLessThan(500);
      await bar.locator('.pb-next').click();
      await expect(bar.locator('.pb-name').first()).toHaveText('Преди службата 3.wav');
      await expect(bar.locator('.pb-next')).toBeDisabled();
      await bar.locator('.pb-repeat').click();
      await expect(page.getByLabel(t('pl_repeat'), { exact: true })).toBeChecked();
      await bar.locator('.pb-next').click();
      await expect(bar.locator('.pb-place')).toHaveText('1 / 3');

      await row.locator('.pl-more').click();
      await page.getByRole('menuitem', { name: t('pl_rename') }).click();
      await page.getByLabel(t('pl_name')).fill('След службата');
      await page.keyboard.press('Enter');
      await expect(bar.locator('.pb-list')).toHaveText('След службата');

      await row.click({ button: 'right' });
      await page.getByRole('menuitem', { name: t('pl_delete') }).click();
      await answer(page);
      await expect(row).toHaveCount(0);
      await api.waitState((x) => !x.mpv.playing, 'the music stopped with its playlist');
      for (const f of files) expect(fs.existsSync(f)).toBe(true);
    });
  });
}

test('playlists: go on without a console, past missing and broken files, to the end', async ({ api }) => {
  const [a, bad, gone, empty, b] = [sound('a.wav', 1), file('bad.mp3', 'no music'), sound('gone.wav', 1), sound('empty.wav', 0), sound('b.wav', 1.5)];
  const id = await playlist(api, 'Тест', [bad, a, gone, empty, b]);
  fs.unlinkSync(gone);
  await api.post(`/api/playlists/${id}/play`);
  await api.waitState((x) => title(x) === 'a.wav', 'the first that can be played');
  const st = await api.waitState((x) => title(x) === 'b.wav', 'the next one, by itself');
  expect(st.mpv.audio_only).toBe(true);
  await api.waitState((x) => !x.mpv.playing, 'the end');
  expect((await api.state()).mpv.playlist).toBeUndefined();
});

test('playlists: the skipped tracks are named while the next one plays', async ({ page, api, lang, t }, ti) => {
  const [bad, gone, a, b] = [file('Тиха нощ.mp3', 'no music'), sound('Радост на света.wav', 1), sound('c.wav', 4), sound('d.wav', 60)];
  const id = await playlist(api, 'Преди службата', [bad, gone, a, b]);
  fs.unlinkSync(gone);
  await openConsole(page, lang);
  await page.getByTitle(t('media_tab'), { exact: true }).first().click();
  await page.getByRole('button', { name: t('media_kind_music'), exact: true }).click();
  await api.post(`/api/playlists/${id}/play`);
  const said = page.locator('.live-panel .player-bar .not-played');
  await expect(said).toHaveText([t('skipped_missing').replace('{name}', 'Радост на света.wav'), t('skipped_broken').replace('{name}', 'Тиха нощ.mp3')]);
  expect(title(await api.state())).toBe('c.wav');
  await evidence(page, ti, 'playlist-skipped');
  await api.waitState((x) => title(x) === 'd.wav', 'the next');
  await expect(said).toHaveCount(0);
});

test('playlists: repeat starts again; with nothing but broken files it stops', async ({ api }) => {
  const ok = await playlist(api, 'Кратък', [sound('k1.wav', 1), sound('k2.wav', 1)], { repeat: true });
  await api.post(`/api/playlists/${ok}/play`);
  await api.waitState((x) => title(x) === 'k2.wav', 'the second');
  await api.waitState((x) => title(x) === 'k1.wav', 'the first again');

  const broken = await playlist(api, 'Счупен', [file('x1.mp3', 'x'), file('x2.mp3', 'y'), sound('x3.wav', 0)], { repeat: true });
  await api.post(`/api/playlists/${broken}/play`);
  await api.waitState((x) => !x.mpv.playing, 'given up');
  const { version } = await api.state();
  await new Promise((r) => setTimeout(r, 800));
  const st = await api.state();
  expect([st.mpv.playing, st.version]).toEqual([false, version]); // and it stays quiet
});

test('playlists: play on under songs; what has its own sound, Stop and Clear All end them', async ({ api }) => {
  const id = await playlist(api, 'Фон', [sound('m1.wav', 60), sound('m2.wav', 60)], { repeat: true });
  const play = async () => {
    await api.post(`/api/playlists/${id}/play`);
    await api.waitState((x) => title(x) === 'm1.wav' && x.mpv.duration > 59, 'the playlist');
  };
  const ended = async (what) => {
    await api.waitState((x) => !x.mpv.playlist, what);
    await new Promise((r) => setTimeout(r, 500));
    expect((await api.state()).mpv.playlist, what).toBeUndefined();
  };
  await api.addSongs('Amazing Grace', 'Велик е Бог');
  const song = await api.songByTitle('Amazing Grace');
  await api.post('/api/service/add', { ...song, id: 'own-audio', background_audio: [sound('own.wav', 60)] });
  await api.post('/api/service/add', { ...song, id: 'film', kind: 'media', source_id: null, media_path: sound('film.wav', 60) });
  await play();
  await api.goLive(0);
  await api.goLive(1);
  await new Promise((r) => setTimeout(r, 500));
  expect(place(await api.state())).toEqual(['m1.wav', 1, 2]);

  // A song with its own audio: that is heard, and the music doesn't come back by itself.
  await api.goLive(2);
  await api.waitState((x) => x.mpv.file?.endsWith('own.wav') && x.mpv.playing, "the song's audio");
  await ended('replaced by a song');
  await api.goLive(0);
  await api.waitState((x) => !x.mpv.playing, "the song's audio over");
  await ended('after the song');

  await play();
  await api.goLive(3);
  await api.waitState((x) => x.mpv.file?.endsWith('film.wav') && x.mpv.playing, 'the video');
  await ended('replaced by a video');

  await play();
  await api.post('/api/mpv/stop');
  await ended('Stop');
  expect((await api.state()).mpv.playing).toBe(false);
  await play();
  await api.post('/api/layers/clear/all');
  await ended('Clear All');
  expect((await api.state()).mpv.playing).toBe(false);

  // Asked for at the same moment: the last one wins, and the list doesn't follow the other.
  await Promise.all([api.post(`/api/playlists/${id}/play`), new Promise((r) => setTimeout(r, 5)).then(() => api.goLive(3))]);
  await api.waitState((x) => x.mpv.file?.endsWith('film.wav') && x.mpv.playing, 'the video');
  await ended('the video asked for last');
});

test('playlists: Fade out takes 3 seconds and leaves the volume and what is started meanwhile alone', async ({ page, api, lang, t }, ti) => {
  const id = await playlist(api, 'Затихване', [sound('f1.wav', 60), sound('f2.wav', 60)]);
  await api.post('/api/mpv/volume', { volume: 55, kind: 'music' });
  await openConsole(page, lang);
  await api.post(`/api/playlists/${id}/play`);
  const fade = page.locator('.live-panel .pb-fade');
  // Another console, with the Media tab open: it says so too, there and in the player.
  const other = await page.context().newPage();
  await openConsole(other, lang);
  await other.getByTitle(t('media_tab'), { exact: true }).first().click();
  await other.getByRole('button', { name: t('media_kind_video'), exact: true }).click();
  const theirs = other.getByRole('button', { name: t('player_fading'), exact: true });
  await expect(theirs).toHaveCount(0);
  const t0 = Date.now();
  await fade.click();
  await expect(fade).toBeDisabled();
  await expect(fade).toHaveText(t('player_fading'));
  await expect(theirs).toHaveCount(2);
  await evidence(other, ti, 'fading');
  await page.waitForTimeout(900);
  expect((await api.state()).mpv.playing, 'still fading').toBe(true);
  await api.waitState((x) => !x.mpv.playing, 'silence');
  expect(Date.now() - t0).toBeGreaterThan(2500);
  expect((await api.state()).mpv.music_volume).toBe(55);
  await expect(theirs).toHaveCount(0);
  await other.close();

  // A video goes live in the middle of the fade: it isn't faded away.
  await api.post(`/api/playlists/${id}/play`);
  await fade.click();
  await page.waitForTimeout(500);
  await api.post('/api/mpv/play', { path: sound('greeting.wav', 60), loop_file: false, audio_only: false });
  await page.waitForTimeout(3500);
  const st = await api.state();
  expect([st.mpv.playing, st.mpv.file.endsWith('greeting.wav'), st.mpv.volume, st.mpv.music_volume]).toEqual([true, true, 100, 55]);
  await api.post('/api/mpv/volume', { volume: 100, kind: 'music' });
});

test('playlists: shuffle plays each track once, and changes while it plays are followed', async ({ api }) => {
  const names = ['s1.wav', 's2.wav', 's3.wav', 's4.wav', 's5.wav'];
  const id = await playlist(api, 'Разбъркан', names.map((n) => sound(n, 60)), { shuffle: true });
  await api.post(`/api/playlists/${id}/play`);
  const heard = [];
  for (let i = 1; i <= 5; i++) {
    heard.push(title(await api.waitState((x) => x.mpv.playlist?.position === i, `track ${i}`)));
    await api.post('/api/playlists/next');
  }
  expect([...heard].sort()).toEqual(names);
  expect(place(await api.state()), 'the last one plays on').toEqual([heard[4], 5, 5]);

  // Back in order; then the heard track is taken out, and is gone after it has played.
  await api.put(`/api/playlists/${id}`, { shuffle: false });
  expect(title(await api.state())).toBe(heard[4]);
  await api.waitState((x) => x.mpv.playlist.position === names.indexOf(heard[4]) + 1, 'its place in the list');
  const p = (await api.get('/api/playlists')).find((x) => x.id === id);
  await api.put(`/api/playlists/${id}`, { tracks: p.tracks.filter((x) => x.name !== heard[4]).map((x) => x.id) });
  expect(title(await api.state())).toBe(heard[4]);
  await api.post('/api/playlists/next');
  const left = names.filter((n) => n !== heard[4]);
  await api.waitState((x) => title(x) === left[0] && x.mpv.playlist.position === 1 && x.mpv.playlist.count === 4, 'the first of those left');
});

test('playlists: quick clicks on Remove and Move each count, also on a slow connection', async ({ page, api, lang, t }) => {
  const names = ['q1.wav', 'q2.wav', 'q3.wav', 'q4.wav', 'q5.wav'];
  const id = await playlist(api, 'Бързо', names.map((n) => sound(n, 5)));
  // The first answer takes longest: without a queue the older list would come last.
  let wait = 900;
  await page.route(`**/api/playlists/${id}`, async (route) => {
    await new Promise((r) => setTimeout(r, wait));
    wait = Math.max(0, wait - 400);
    await route.continue();
  });
  await openConsole(page, lang);
  await page.getByTitle(t('media_tab'), { exact: true }).first().click();
  await page.getByRole('button', { name: t('media_kind_music'), exact: true }).click();
  const tracks = page.locator('.pl-tracks .compact-row');
  await tracks.first().click();
  const [out, down] = [page.getByRole('button', { name: t('pl_take_out') }), page.getByRole('button', { name: t('pl_down') })];
  await out.click();
  await out.click();
  // q3 is marked now: two places down.
  await down.click();
  await down.click();
  const want = ['q4.wav', 'q5.wav', 'q3.wav'];
  await expect(tracks).toHaveText(want);
  await expect.poll(async () => (await api.get('/api/playlists')).find((p) => p.id === id).tracks.map((x) => x.name)).toEqual(want);
  await page.waitForTimeout(600);
  await expect(tracks).toHaveText(want);
});

test('playlists: a file dialog that fails says so in the "add music" window', async ({ page, api, lang, t }) => {
  await playlist(api, 'Празен', [sound('one.wav', 5)]);
  await page.route('**/api/media/pick', (route) => route.fulfill({ status: 500, body: 'No file dialog here' }));
  await openConsole(page, lang);
  await page.getByTitle(t('media_tab'), { exact: true }).first().click();
  await page.getByRole('button', { name: t('media_kind_music'), exact: true }).click();
  await page.locator('.pl-add').click();
  await page.locator('.pl-files').click();
  await expect(page.locator('.pl-pick-status')).toContainText('No file dialog here');
  expect(await clippedIn(page, '.ow-dialog')).toEqual([]);
});
