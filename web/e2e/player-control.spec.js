// Settings > General > Videos and music (the decoder, the fade-out time, mpv's own options), and
// the two volumes. With a real mpv that has no picture and no sound (e2e/server.mjs); skipped where
// there is none.
import { test, expect, openConsole, clippedIn, evidence, dataDir } from './helpers.js';
import fs from 'node:fs';
import path from 'node:path';

function silentWav(name, secs) {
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
const play = (api, name, audio_only) => api.post('/api/mpv/play', { path: silentWav(name, 60), loop_file: false, audio_only });

test.beforeEach(async ({ api }) => {
  const ok = await play(api, 'probe.wav', true).then(() => true, () => false);
  test.skip(!ok, 'no mpv');
  await api.post('/api/mpv/stop');
});
test.afterEach(async ({ api }) => {
  await api.post('/api/mpv/stop').catch(() => {});
  await api.post('/api/mpv/options', { options: '' }).catch(() => {});
  for (const kind of ['music', 'video']) await api.post('/api/mpv/volume', { volume: 100, kind });
  await api.patchSettings({ fade_out_secs: 3, video_decoding: 'auto' });
});

async function openSettings(page) {
  await page.keyboard.press('Control+Comma');
  const card = page.locator('[data-player]');
  await card.scrollIntoViewIfNeeded();
  return card;
}

test('music and videos: the slider is for what plays', async ({ page, api, lang, t }, ti) => {
  await openConsole(page, lang);
  const bar = page.locator('.live-panel .player-bar');
  await page.getByTitle(t('media_tab'), { exact: true }).first().click();
  const row = page.locator('.media-kinds ~ .panel-pad label.col-gap');
  const path = page.getByPlaceholder(t('media_path'));

  // Nothing plays: of what is chosen.
  await path.fill('/films/a.mp4');
  await expect(row).toContainText(`${t('volume_video')}: 100%`);
  await path.fill('/music/a.mp3');
  await expect(row).toContainText(`${t('volume_music')}: 100%`);
  await row.locator('input').fill('25');
  await api.waitState((x) => x.mpv.music_volume === 25 && x.mpv.video_volume === 100, 'the music’s');
  await evidence(page, ti, 'media-volume-music');

  await play(api, 'film.wav', false);
  await expect(bar.locator('.pb-volume')).toHaveAccessibleName(t('volume_video'));
  await expect(bar.locator('.pb-volume')).toHaveValue('100');
  await expect(row).toContainText(`${t('volume_video')}: 100%`);
  await bar.locator('.pb-volume').fill('80');
  await play(api, 'music.wav', true);
  await expect(bar.locator('.pb-volume')).toHaveAccessibleName(t('volume_music'));
  await expect(bar.locator('.pb-volume')).toHaveValue('25');
  await expect(row).toContainText(`${t('volume_music')}: 25%`);
  const { mpv } = await api.state();
  expect([mpv.volume, mpv.music_volume, mpv.video_volume]).toEqual([25, 25, 80]);
});

test('the decoder and the fade-out time', async ({ page, api, lang, t }, ti) => {
  // Brought from the church's Windows computer: the longest of the names, shown whole.
  await api.patchSettings({ video_decoding: 'dxva2' });
  await openConsole(page, lang);
  const card = await openSettings(page);
  expect(await clippedIn(page, '[data-player]')).toEqual([]);
  await evidence(page, ti, 'player-settings');
  await page.keyboard.press('Escape');
  await api.patchSettings({ video_decoding: 'auto' });
  await openSettings(page);
  const decoding = card.getByLabel(t('video_decoding'));
  await expect(decoding).toHaveValue('auto');
  await expect(card).toContainText('hwdec=auto-safe');
  await decoding.selectOption('software');
  await expect(card).toContainText('hwdec=no');
  const fade = card.getByLabel(t('fade_out_time'));
  await fade.fill('60');
  await fade.press('Enter');
  await expect(fade).toHaveValue('10');
  await fade.fill('1');
  await page.keyboard.press('Escape');
  await expect(card).toHaveCount(0);
  const { settings } = await api.state();
  expect([settings.video_decoding, settings.fade_out_secs]).toEqual(['software', 1]);

  await page.getByTitle(t('media_tab'), { exact: true }).first().click();
  await play(api, 'music.wav', true);
  const button = page.getByRole('button', { name: t('pl_fade') });
  await expect(button).toHaveAttribute('title', t('pl_fade_hint').replace('{n}', '1'));
  const t0 = Date.now();
  await button.click();
  await api.waitState((x) => !x.mpv.playing, 'silence');
  expect(Date.now() - t0).toBeGreaterThan(800);
  expect(Date.now() - t0).toBeLessThan(2500);
});

test('mpv’s own options: refused by name, tried by mpv, and never in the way of a service', async ({ page, api, lang, t }, ti) => {
  await openConsole(page, lang);
  const card = await openSettings(page);
  const options = card.getByLabel(t('mpv_options'));
  const kept = async () => (await api.get('/api/mpv/options')).options;
  const say = async (text) => {
    await options.fill(text);
    await options.press('Enter');
  };

  // Nothing is set: only who looks for it sees it.
  await expect(options).toBeHidden();
  await expect(card.getByLabel(t('video_decoding'))).toBeVisible();
  await card.getByText(t('settings_advanced'), { exact: true }).click();
  await say('--deinterlace --script=x.lua');
  await expect(card.getByRole('alert')).toHaveText(t('opt_not_here').replace('{option}', '--script'));
  await expect(card).toContainText('--profile --af');
  await card.scrollIntoViewIfNeeded();
  expect(await clippedIn(page, '[data-player]')).toEqual([]);
  await evidence(page, ti, 'mpv-options-refused');
  await say('--deinterlace --scale nothing');
  await expect(card.getByRole('alert')).toHaveText(t('opt_not_taken').replace('{option}', '--scale=nothing'));
  await evidence(page, ti, 'mpv-options-not-taken');
  expect(await kept()).toBe('');
  // It isn't left behind unsaid, neither for another part of Settings nor for the console.
  await page.locator('.dlg-nav button[data-tab="network"]').click();
  await expect(page.getByText(t('settings_leave_unsaved'))).toBeVisible();
  await page.getByRole('button', { name: t('ask_keep_editing') }).click();

  await options.fill('--af=loudnorm --sub-font=ends-in-a-service');
  await page.keyboard.press('Escape');
  await expect(card).toHaveCount(0);
  expect(await kept()).toBe('--af=loudnorm --sub-font=ends-in-a-service');

  // The e2e mpv ends at once with that font, when it is to play for OpenWorship.
  await play(api, 'film.wav', false);
  await api.waitState((x) => x.mpv.playing && x.mpv.options_failed && x.mpv.duration > 59, 'playing without them');
  expect(JSON.stringify(await api.state())).not.toContain('loudnorm');
  await page.getByTitle(t('media_tab'), { exact: true }).first().click();
  await expect(page.locator('.mpv-trouble')).toContainText(t('mpv_options_failed'));
  await evidence(page, ti, 'mpv-options-failed');
  await openSettings(page);
  await expect(options).toBeVisible();
  await expect(card.getByRole('alert')).toHaveText(t('mpv_options_failed'));
  await say('--af=loudnorm');
  await expect(card.getByRole('alert')).toHaveCount(0);
  await play(api, 'film2.wav', false);
  await api.waitState((x) => x.mpv.playing && x.mpv.duration > 59 && !x.mpv.options_failed, 'playing with them');
});
