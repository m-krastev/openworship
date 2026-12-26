// The Media tab: its Play button, the Loop box, and music.
import { test, expect, openConsole, dataDir, evidence } from './helpers.js';
import fs from 'node:fs';
import path from 'node:path';

function sound(name, secs) {
  const n = 8000 * secs;
  const b = Buffer.alloc(44 + n, 0x80);
  b.write('RIFF', 0); b.writeUInt32LE(36 + n, 4); b.write('WAVEfmt ', 8);
  b.writeUInt32LE(16, 16); b.writeUInt16LE(1, 20); b.writeUInt16LE(1, 22);
  b.writeUInt32LE(8000, 24); b.writeUInt32LE(8000, 28); b.writeUInt16LE(1, 32); b.writeUInt16LE(8, 34);
  b.write('data', 36); b.writeUInt32LE(n, 40);
  const file = path.join(dataDir(), '..', name);
  fs.writeFileSync(file, b);
  return file;
}

test.beforeEach(async ({ api }) => {
  const ok = await api.post('/api/mpv/play', { path: sound('probe.wav', 1), loop_file: false, audio_only: true }).then(() => true, () => false);
  test.skip(!ok, 'no mpv');
  await api.post('/api/mpv/stop');
});
test.afterEach(async ({ api }) => {
  await api.post('/api/mpv/loop', { loop_file: false }).catch(() => {});
  await api.post('/api/mpv/stop').catch(() => {});
});

async function mediaTab(page, t, file) {
  await page.getByTitle(t('media_tab'), { exact: true }).first().click();
  await page.getByPlaceholder(t('media_path'), { exact: true }).fill(file);
}

test('media tab: Loop stays on for what Play starts', async ({ page, api, lang, t }) => {
  await openConsole(page, lang);
  // Not one of the music endings: played as a video.
  const file = sound('loop.wav', 60).replace(/wav$/, 'mp4');
  fs.copyFileSync(file.replace(/mp4$/, 'wav'), file);
  await mediaTab(page, t, file);
  await page.getByLabel(t('media_loop')).first().check();
  await page.getByRole('button', { name: `▶ ${t('media_play')}` }).click();
  await api.waitState((x) => x.mpv.playing && x.mpv.duration > 59, 'playing');
  await page.waitForTimeout(700);
  expect((await api.state()).mpv.loop_file).toBe(true);

  // Not ticked: the next one doesn't repeat.
  await page.getByLabel(t('media_loop')).first().uncheck();
  await page.getByRole('button', { name: `▶ ${t('media_play')}` }).click();
  await api.waitState((x) => x.mpv.playing && !x.mpv.loop_file, 'once');
});

test('media tab: music from Play leaves the live slide alone and goes on when a song goes live', async ({ page, api, lang, t }) => {
  await openConsole(page, lang);
  await api.addSongs('Amazing Grace', 'Велик е Бог');
  await api.goLive(0);
  await mediaTab(page, t, sound('before-service.wav', 60));
  await page.getByRole('button', { name: `▶ ${t('media_play')}` }).click();
  await api.waitState((x) => x.mpv.playing && x.mpv.duration > 59, 'playing');
  expect((await api.state()).layers.slide.item.kind).toBe('song');
  await api.goLive(1);
  await page.waitForTimeout(700);
  expect((await api.state()).mpv.playing).toBe(true);
});

test('media tab: the buttons for what plays are on only while something does', async ({ page, api, lang, t }, ti) => {
  await openConsole(page, lang);
  await mediaTab(page, t, sound('quiet.wav', 60));
  const tab = page.locator('.library-panel');
  const button = (name) => tab.getByRole('button', { name, exact: true });
  const all = [t('remote_pause'), '-10s', '+10s', t('pl_fade'), t('remote_stop')];
  for (const name of all) await expect(button(name)).toBeDisabled();
  await evidence(page, ti, 'media-buttons-off');
  await button(`▶ ${t('media_play')}`).click();
  for (const name of all) await expect(button(name)).toBeEnabled();
  // Paused: the same word here and in the player bar.
  await button(t('remote_pause')).click();
  await expect(button(t('player_continue'))).toBeEnabled();
  await expect(page.locator('.live-panel .pb-play')).toHaveAttribute('title', t('player_continue'));
  await evidence(page, ti, 'media-buttons-paused');
  await button(t('player_continue')).click();
  await api.waitState((x) => x.mpv.playing && !x.mpv.paused, 'goes on');
  await button(t('remote_stop')).click();
  for (const name of all) await expect(button(name)).toBeDisabled();
});
