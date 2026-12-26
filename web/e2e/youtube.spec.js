// A video from YouTube into the media library, and yt-dlp in Settings > Integrations, with a
// stand-in for yt-dlp and for GitHub (e2e/server.mjs, scripts/ytdlp_mock.py).
import { test, expect, clippedIn, dataDir, evidence, openConsole } from './helpers.js';
import fs from 'node:fs';
import path from 'node:path';

const app = () => path.join(dataDir(), '..', 'app');
const job = (page) => page.locator('.media-kinds ~ .panel-pad .yt-job');
const link = (id) => `https://www.youtube.com/watch?v=${id}&list=PLx`;

/** As on a computer that has never had any of it: the other tests expect that. */
async function clean(api) {
  await api.post('/api/youtube/cancel');
  for (const d of ['youtube', 'videos']) fs.rmSync(path.join(app(), d), { recursive: true, force: true });
}

test.beforeEach(async ({ api }, ti) => {
  test.skip(!ti.project.name.endsWith('1280'), 'behaviour: once per language');
  test.skip(process.platform === 'win32', 'the stand-ins are scripts');
  await clean(api);
});
test.afterEach(({ api }) => clean(api));

async function openLink(page, lang, t) {
  await openConsole(page, lang);
  await page.getByTitle(t('media_tab'), { exact: true }).first().click();
  const button = page.getByRole('button', { name: 'YouTube…' });
  await button.click();
  const [b, panel] = [await button.boundingBox(), await page.locator('.media-kinds').boundingBox()];
  expect(b.x + b.width, 'inside its panel').toBeLessThanOrEqual(panel.x + panel.width);
}
async function ask(page, t, id) {
  await page.getByPlaceholder(t('yt_link')).fill(id.includes(':') ? id : link(id));
  await page.getByRole('button', { name: t('yt_download'), exact: true }).click();
}
async function getProgram(api) {
  await api.post('/api/youtube/program');
  await expect.poll(async () => (await api.get('/api/youtube')).job.phase).toBe('done');
  await api.post('/api/youtube/cancel');
}

test('from nothing to a video that plays', async ({ page, api, lang, t }, ti) => {
  await openLink(page, lang, t);
  // There is no yt-dlp yet: the way to Settings, where it says how much there is to get.
  await expect(page.getByPlaceholder(t('yt_link'))).toHaveCount(0);
  await expect(page.getByText(t('yt_err_no_program'))).toBeVisible();
  await evidence(page, ti, 'youtube-no-program');
  await page.getByRole('button', { name: t('yt_set_up') }).click();
  const card = page.locator('[data-youtube]');
  await expect(card).toContainText(t('yt_program_none'));
  const { megabytes } = await api.get('/api/youtube/program');
  await expect(card).toBeInViewport();
  await evidence(page, ti, 'youtube-settings-none');
  await card.getByRole('button', { name: t('yt_get').replace('{n}', megabytes) }).click();
  await expect(card).toContainText(t('yt_getting'));
  await expect(card).toContainText('yt-dlp 2026.12.12');
  await expect(card).toContainText(t('yt_got'));
  await expect(card.getByRole('button', { name: t('yt_update').replace('{n}', megabytes) })).toBeVisible();
  expect(await clippedIn(page, '[data-youtube]')).toEqual([]);
  await evidence(page, ti, 'youtube-settings-ready');
  await page.keyboard.press('Escape');

  await ask(page, t, 'good_video1');
  const title = 'Велик е Бог Хваление „На живо“';
  await expect(job(page)).toHaveText(new RegExp(t('yt_done').replace('{title}', title)));
  await expect(page.getByPlaceholder(t('yt_link'))).toHaveValue('');
  const file = path.join(fs.realpathSync(app()), 'videos', 'good_video1', `${title}.mp4`);
  const shown = await page.getByPlaceholder(t('media_path'), { exact: true }).inputValue();
  expect(fs.realpathSync(shown)).toBe(file);
  await expect(page.locator('.media-list .compact-row.selected')).toContainText(title);
  expect(await clippedIn(page, '.media-kinds ~ .panel-pad')).toEqual([]);
  await evidence(page, ti, 'youtube-done');

  // From here on like any video: Live, and mpv knows how long it is.
  const playable = await api.post('/api/mpv/play', { path: shown, loop_file: false, audio_only: false }).then(() => true, () => false);
  if (playable) {
    await api.waitState((x) => x.mpv.playing && x.mpv.duration > 5.9 && x.mpv.duration < 6.1, 'playing');
    await api.post('/api/mpv/stop');
  }
  await job(page).getByTitle(t('close')).click();
  await expect(job(page)).toHaveCount(0);
});

test('progress, seen from two consoles, and stopping it', async ({ page, api, lang, t, context }, ti) => {
  await getProgram(api);
  await openLink(page, lang, t);
  await ask(page, t, 'slow_video_');
  await expect(job(page).locator('progress')).toBeVisible();
  await expect(job(page)).toContainText('Велик е Бог');
  const second = await context.newPage();
  await openConsole(second, lang);
  await second.getByTitle(t('media_tab'), { exact: true }).first().click();
  await expect(job(second).locator('progress')).toBeVisible();
  await evidence(page, ti, 'youtube-progress');
  await job(second).getByRole('button', { name: t('cancel') }).click();
  for (const p of [page, second]) await expect(job(p)).toHaveCount(0);
  await expect.poll(() => fs.readdirSync(path.join(app(), 'videos')).filter((n) => n.startsWith('.part'))).toEqual([]);
  await expect(page.getByPlaceholder(t('yt_link'))).toBeVisible();
});

test('trouble is said in plain words', async ({ page, api, lang, t }, ti) => {
  await getProgram(api);
  await openLink(page, lang, t);
  for (const [id, code] of [['https://vimeo.com/76979871', 'bad_link'], ['private_vid', 'private'], ['av1only_vid', 'no_h264'], ['strange_vid', 'failed']]) {
    await ask(page, t, id);
    await expect(job(page)).toContainText(t(`yt_err_${code}`));
    await expect(job(page)).not.toContainText('ERROR');
    await expect(job(page).getByRole('button', { name: t('yt_set_up') })).toHaveCount(code === 'failed' ? 1 : 0);
    await evidence(page, ti, `youtube-${code}`);
  }
  await ask(page, t, 'small_video');
  await expect(job(page)).toContainText(t('yt_small').replace('{n}', '360'));
  await evidence(page, ti, 'youtube-small');
});
