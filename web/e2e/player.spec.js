// The player in the Live panel: a timeline that counts on, dragging it, pause, loop, volume, the
// end of a file, and playing it again. With a real mpv that has no picture and no sound
// (e2e/server.mjs); skipped where there is none.
import { test, expect, openConsole, clippedIn, evidence, dataDir } from './helpers.js';
import fs from 'node:fs';
import path from 'node:path';

/** A silent WAV of `secs` seconds (8 kHz, 8 bit). */
function silentWav(name, secs) {
  const rate = 8000;
  const n = rate * secs;
  const b = Buffer.alloc(44 + n, 0x80);
  b.write('RIFF', 0); b.writeUInt32LE(36 + n, 4); b.write('WAVEfmt ', 8);
  b.writeUInt32LE(16, 16); b.writeUInt16LE(1, 20); b.writeUInt16LE(1, 22);
  b.writeUInt32LE(rate, 24); b.writeUInt32LE(rate, 28); b.writeUInt16LE(1, 32); b.writeUInt16LE(8, 34);
  b.write('data', 36); b.writeUInt32LE(n, 40);
  const file = path.join(dataDir(), '..', name);
  fs.writeFileSync(file, b);
  return file;
}

const mediaItem = (file) => ({
  id: `m-${path.basename(file)}-${Date.now()}`, kind: 'media', title: path.basename(file), subtitle: file,
  slides: [{ id: 's1', tag: '▶', openlp_key: null, section_type: 'other', text: '', raw_text: '', footer: null, verse_ref: null, bible_meta: null }],
  notes: '', theme_name: null, source_id: null, authors: null, copyright: null, ccli_number: null, media_path: file, macro_id: null
});

const secs = (text) => {
  const p = text.split('/')[0].trim().split(':').map(Number);
  return p.reduce((a, x) => a * 60 + x, 0);
};

test.beforeEach(async ({ api }) => {
  const ok = await api.post('/api/mpv/play', { path: silentWav('probe.wav', 1), loop_file: false, audio_only: true }).then(() => true, () => false);
  test.skip(!ok, 'no mpv');
  await api.post('/api/mpv/stop');
});
test.afterEach(async ({ api }) => {
  await api.post('/api/mpv/loop', { loop_file: false }).catch(() => {});
  await api.post('/api/mpv/volume', { volume: 100 }).catch(() => {});
  await api.post('/api/mpv/stop').catch(() => {});
});

for (const layout of ['classic', 'show']) {
  test.describe(layout, () => {
    test.use({ layout });
    test('player: timeline, drag, pause, loop, volume, stop, play again', async ({ page, api, lang, t }, ti) => {
      await openConsole(page, lang);
      const bar = page.locator('.live-panel .player-bar');
      await expect(bar).toHaveCount(0);

      await api.post('/api/service/add', mediaItem(silentWav('Видео за поздрав с едно доста дълго име на файла.wav', 270)));
      await api.goLive(0);
      const time = bar.locator('.pb-time');
      const seek = bar.locator('.pb-seek');
      await expect(time).toContainText('/ 04:30');
      const t0 = secs(await time.textContent());
      await expect.poll(async () => secs(await time.textContent())).toBeGreaterThan(t0 + 1);

      // Inside the panel and the window, nothing cut off.
      const box = await bar.boundingBox();
      const panel = await page.locator('.live-panel').boundingBox();
      expect(box.x + box.width).toBeLessThanOrEqual(panel.x + panel.width + 1);
      expect(box.y + box.height).toBeLessThanOrEqual(Math.min(panel.y + panel.height, page.viewportSize().height) + 1);
      expect(await clippedIn(page, '.live-panel')).toEqual([]);

      // Drag the handle to the middle: mpv goes there, once, on release.
      let jumps = 0;
      page.on('request', (r) => { if (r.url().endsWith('/api/mpv/seek')) jumps += 1; });
      const s = await seek.boundingBox();
      await page.mouse.move(s.x + 9, s.y + s.height / 2);
      await page.mouse.down();
      await page.mouse.move(s.x + s.width / 4, s.y + s.height / 2, { steps: 4 });
      await page.mouse.move(s.x + s.width / 2, s.y + s.height / 2, { steps: 4 });
      expect(jumps).toBe(0);
      await expect.poll(async () => Math.abs(secs(await time.textContent()) - 135)).toBeLessThan(6);
      await page.mouse.up();
      await expect.poll(() => jumps).toBe(1);
      const st = await api.waitState((x) => Math.abs(x.mpv.position - 135) < 6, 'the jump');
      expect(st.mpv.playing).toBe(true);
      await evidence(page, ti, `player-${layout}`);

      // The arrow keys belong to the slides again after a drag; with the keyboard they jump 5 s.
      await expect.poll(() => page.evaluate(() => document.activeElement?.className || '')).not.toContain('pb-seek');
      await bar.locator('.pb-play').click();
      await api.waitState((x) => x.mpv.paused, 'pause');
      await page.waitForTimeout(700);
      const held = await time.textContent();
      await page.waitForTimeout(1200);
      expect(await time.textContent()).toBe(held);
      await seek.press('ArrowRight');
      await expect.poll(async () => secs(await time.textContent()) - secs(held)).toBeGreaterThanOrEqual(4);
      await seek.evaluate((el) => el.blur());
      await bar.locator('.pb-play').click();
      await api.waitState((x) => !x.mpv.paused, 'going on');

      await bar.locator('.pb-loop').click();
      await api.waitState((x) => x.mpv.loop_file, 'loop');
      await expect(bar.locator('.pb-loop')).toHaveAttribute('aria-pressed', 'true');
      await bar.locator('.pb-volume').fill('40');
      await api.waitState((x) => x.mpv.volume === 40, 'volume');

      await bar.locator('.pb-stop').click();
      await api.waitState((x) => !x.mpv.playing, 'stop');
      await expect(seek).toBeDisabled();
      await bar.locator('.pb-play').click();
      await api.waitState((x) => x.mpv.playing && x.mpv.duration > 269, 'play again');
      await expect(time).toContainText('/ 04:30');
    });
  });
}

test('player: a video stops when another item goes live; music started by hand plays on', async ({ page, api, lang }) => {
  await openConsole(page, lang);
  await api.post('/api/service/add', mediaItem(silentWav('video.wav', 60)));
  await api.addSongs('Amazing Grace', 'Велик е Бог');
  await api.goLive(0);
  await api.waitState((x) => x.mpv.playing && x.mpv.duration > 59, 'the video');
  await api.goLive(1);
  await api.waitState((x) => !x.mpv.playing, 'the video stopped');
  await expect(page.locator('.live-panel .player-bar')).toHaveCount(0);

  // Even a video started directly via /api/mpv/play (not audio-only) stops when a song goes live.
  await api.post('/api/mpv/play', { path: silentWav('direct.wav', 60), loop_file: false, audio_only: false });
  await api.waitState((x) => x.mpv.playing && !x.mpv.audio_only, 'direct video');
  await api.goLive(2);
  await api.waitState((x) => !x.mpv.playing, 'direct video stopped on live change');

  // Clear All also stops playback.
  await api.post('/api/mpv/play', { path: silentWav('clearme.wav', 60), loop_file: false, audio_only: false });
  await api.waitState((x) => x.mpv.playing, 'clearme video');
  await api.post('/api/layers/clear/all');
  await api.waitState((x) => !x.mpv.playing, 'stopped on clear all');

  // Manual audio-only music still plays on across slide changes.
  await api.post('/api/mpv/play', { path: silentWav('music.wav', 60), loop_file: false, audio_only: true });
  await api.goLive(2);
  await page.waitForTimeout(600);
  expect((await api.state()).mpv.playing).toBe(true);
});

test('player: the end of a file is noticed; a file that will not open too; a song keeps its audio', async ({ page, api, lang }) => {
  await openConsole(page, lang);
  const bar = page.locator('.live-panel .player-bar');
  // From the Media tab, nothing live: there while it plays, gone at its end.
  await api.post('/api/mpv/play', { path: silentWav('kratko.wav', 2), loop_file: false, audio_only: true });
  await expect(bar.locator('.pb-time')).toContainText('/ 00:02');
  await expect(bar).toHaveCount(0);
  expect((await api.state()).mpv.playing).toBe(false);

  // A live video that ended can be played again.
  await api.post('/api/service/add', mediaItem(silentWav('live.wav', 40)));
  await api.goLive(0);
  await api.waitState((x) => x.mpv.duration === 40, 'its length');
  await api.post('/api/mpv/seek', { position: 38.5 });
  await api.waitState((x) => !x.mpv.playing, 'its end');
  await bar.locator('.pb-play').click();
  await api.waitState((x) => x.mpv.playing, 'playing again');
  await api.post('/api/mpv/stop');
  await api.post('/api/layers/clear/all');
  await api.post('/api/service/clear');

  const broken = path.join(dataDir(), '..', 'broken.mp4');
  fs.writeFileSync(broken, 'not a video');
  await api.post('/api/mpv/play', { path: broken, loop_file: false, audio_only: false });
  await api.waitState((x) => !x.mpv.playing, 'the broken file given up');
  await api.waitState((x) => x.mpv.not_played?.length, 'which one');

  // A song with two tracks: the second follows the first.
  const song = await api.songByTitle('Amazing Grace');
  const a = silentWav('one.wav', 2);
  const b = silentWav('two.wav', 60);
  await api.post('/api/service/add', { ...song, background_audio: [a, b] });
  await api.goLive(0);
  await expect(bar.locator('.pb-name')).toContainText('one.wav (+1)');
  await expect(bar.locator('.pb-name')).toContainText('two.wav');
  await expect(bar.locator('.pb-time')).toContainText('/ 01:00');
  await expect(bar.locator('.pb-play')).toHaveCount(1);
});

test('player: a file that is gone or can\'t be played is named, until the next thing plays', async ({ page, api, lang, t }, ti) => {
  await openConsole(page, lang);
  await page.getByTitle(t('media_tab'), { exact: true }).first().click();
  const said = [page.locator('.live-panel .player-bar .not-played'), page.locator('.library-panel .not-played')];
  const says = async (key, name) => {
    for (const s of said) await expect(s).toHaveText(t(key).replace('{name}', name));
  };
  const broken = path.join(dataDir(), '..', 'Поздрав от мисионерите.mp4');
  fs.writeFileSync(broken, 'not a video');
  // From the Media tab, over nothing.
  await page.getByPlaceholder(t('media_path'), { exact: true }).fill(broken);
  await page.getByRole('button', { name: `▶ ${t('media_play')}` }).click();
  await says('not_played_broken', 'Поздрав от мисионерите.mp4');
  await evidence(page, ti, 'player-broken');
  expect(await clippedIn(page, '.library-panel')).toEqual([]);
  // From the service, and gone from the disk since.
  await api.post('/api/service/add', mediaItem(broken));
  fs.unlinkSync(broken);
  await api.goLive(0);
  await says('not_played_missing', 'Поздрав от мисионерите.mp4');
  await evidence(page, ti, 'player-missing');
  // It goes with the next thing that plays.
  await api.post('/api/mpv/play', { path: silentWav('next.wav', 60), audio_only: true });
  for (const s of said) await expect(s).toHaveCount(0);
});
