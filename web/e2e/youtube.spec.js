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
  await api.post('/api/youtube/settings', { format: 'h264', lines: 1080, rate: 0, cookies: '', ipv4: false, proxy: '', options: '' });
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
  await expect(page.locator('.lib-list .lib-row.selected')).toContainText(title);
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

test('first the video is checked', async ({ page, lang, t }, ti) => {
  await page.route('**/api/youtube', (r) => r.fulfill({ json: { ready: true, allowed: true, lines: 1080, job: { id: 1, programs: false, phase: 'looking', title: '', bytes: 0, total: 0 } } }));
  await openLink(page, lang, t);
  await expect(job(page)).toContainText(lang === 'bg' ? 'Проверка на видеото…' : 'Checking the video…');
  expect(await clippedIn(page, '.media-kinds ~ .panel-pad')).toEqual([]);
  await evidence(page, ti, 'youtube-looking');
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

test('a video that comes leaves what was chosen meanwhile', async ({ page, api, lang, t }, ti) => {
  test.slow(); // one download after the other
  await getProgram(api);
  const dir = fs.mkdtempSync(path.join(dataDir(), 'yt-'));
  const own = ['first.mp4', 'second.mp4'].map((n) => path.join(dir, n));
  for (const f of own) fs.writeFileSync(f, 'x');
  await api.post('/api/media/add', { paths: own });
  await openLink(page, lang, t);
  const chosen = page.getByPlaceholder(t('media_path'), { exact: true });
  const search = page.locator('.lib-search input');
  const selected = page.locator('.lib-list .lib-row.selected');
  const show = job(page).getByRole('button', { name: t('yt_show') });
  const kind = (k) => page.locator('.media-kinds').getByText(t(k), { exact: true }).click();
  const row = (n) => page.locator('.lib-row', { hasText: n });
  const came = () => expect(job(page)).toContainText(t('yt_done').split('{title}')[1], { timeout: 15_000 });
  const start = async (id = 'shorter_vid') => {
    // Out of the library, so that it is downloaded again and takes its time.
    const old = (await api.get('/api/media/library')).filter((m) => m.path.includes('videos') && m.path.includes(id));
    await api.post('/api/media/delete', { ids: old.map((m) => m.id) });
    await ask(page, t, id);
    await expect(job(page).locator('progress')).toBeVisible();
  };

  // Another file.
  await row('first.mp4').click();
  await start();
  await row('second.mp4').click();
  await came();
  await expect(chosen).toHaveValue(own[1]);
  await expect(selected).toContainText('second.mp4');
  expect(await clippedIn(page, '.media-kinds ~ .panel-pad')).toEqual([]);
  await evidence(page, ti, 'youtube-show');
  await show.click();
  await expect(chosen).toHaveValue(/shorter_vid.*\.mp4$/);
  await expect(selected).toContainText('Велик е Бог');
  await expect(show).toHaveCount(0);

  // A search, which stays; pressing the button takes it away.
  await start();
  await search.fill('first');
  await came();
  await expect(search).toHaveValue('first');
  await expect(row('second.mp4')).toHaveCount(0);
  await show.click();
  await expect(search).toHaveValue('');
  await expect(selected).toContainText('Велик е Бог');

  // The other kind of media, and back.
  await row('first.mp4').click();
  await start();
  await kind('media_kind_music');
  await expect.poll(async () => (await api.get('/api/youtube')).job.phase, { timeout: 15_000 }).toBe('done');
  await page.waitForTimeout(1200);
  await kind('media_kind_video');
  await expect(show).toBeVisible();
  await expect(chosen).toHaveValue(own[0]);

  // A path half typed, and a field that is about to be typed in.
  await start();
  await chosen.fill('/half/a pa');
  await came();
  await expect(chosen).toHaveValue('/half/a pa');
  await start();
  await search.focus();
  await came();
  await expect(chosen).toHaveValue('/half/a pa');
  await expect(show).toBeVisible();

  // The chosen file while it is dragged.
  await row('first.mp4').click();
  await start();
  const data = await page.evaluateHandle(() => new DataTransfer());
  await row('first.mp4').dispatchEvent('dragstart', { dataTransfer: data });
  await came();
  await expect(chosen).toHaveValue(own[0]);
  await expect(selected).toContainText('first.mp4');
  await row('first.mp4').dispatchEvent('dragend', { dataTransfer: data });

  // Nothing touched, also with another tab open for a while: selected as ever.
  await start();
  await page.locator('.library-panel .tabs button').first().click();
  await expect.poll(async () => (await api.get('/api/youtube')).job.phase, { timeout: 15_000 }).toBe('done');
  await page.waitForTimeout(1200);
  await page.getByTitle(t('media_tab'), { exact: true }).first().click();
  await expect(selected).toContainText('Велик е Бог');
  await expect(chosen).toHaveValue(/shorter_vid.*\.mp4$/);
  await expect(show).toHaveCount(0);

  // Also in a folder that is closed.
  const { id: folder } = await api.post('/api/media/folders', { name: 'Closed', parent_id: null });
  const video = (await api.get('/api/media/library')).find((m) => m.path.includes('shorter_vid'));
  await api.post('/api/media/move', { ids: [video.id], folder_id: folder });
  await ask(page, t, 'shorter_vid');
  await expect(job(page)).toContainText(t('yt_kept').split('{title}')[1]);
  await expect(selected).toContainText('Велик е Бог');
  await api.post('/api/media/delete', { ids: (await api.get('/api/media/library')).map((m) => m.id) });
  await api.del(`/api/media/folders/${folder}`);
});

test('the link stays until the video is here, and Try again is one press', async ({ page, api, lang, t, context }, ti) => {
  await getProgram(api);
  await openLink(page, lang, t);
  const field = page.getByPlaceholder(t('yt_link'));
  const want = page.getByRole('combobox', { name: t('yt_want') });
  const again = job(page).getByRole('button', { name: t('yt_again') });
  const asked = [];
  page.on('request', (r) => { if (r.method() === 'POST' && r.url().endsWith('/api/youtube')) asked.push(r.postDataJSON()); });

  // Stopped.
  await want.selectOption('480');
  await ask(page, t, 'slow_video_');
  await job(page).getByRole('button', { name: t('cancel') }).click();
  await expect(field).toHaveValue(link('slow_video_'));
  await expect(want).toHaveValue('480');

  // Failed: again with one press, the same one in the same quality. Only here.
  await want.selectOption('sound');
  await ask(page, t, 'offline_vid');
  await expect(job(page)).toContainText(t('yt_err_offline'));
  await expect(field).toHaveValue(link('offline_vid'));
  await expect(want).toHaveValue('sound');
  await evidence(page, ti, 'youtube-again');
  const second = await context.newPage();
  await openConsole(second, lang);
  await second.getByTitle(t('media_tab'), { exact: true }).first().click();
  await expect(job(second)).toContainText(t('yt_err_offline'));
  await expect(job(second).getByRole('button', { name: t('yt_again') })).toHaveCount(0);
  await second.close();
  const { job: first } = await api.get('/api/youtube');
  await again.click();
  await expect.poll(async () => (await api.get('/api/youtube')).job.id).not.toBe(first.id);
  await expect(job(page)).toContainText(t('yt_err_offline'));

  // Something else typed since: that stays, and Try again is still about the one that failed.
  await field.fill(link('good_video1'));
  await again.click();
  await expect.poll(() => asked.length).toBe(4);
  expect(asked.slice(1)).toEqual(Array(3).fill({ link: link('offline_vid'), sound: true }));
  await expect(job(page)).toContainText(t('yt_err_offline'));
  await expect(field).toHaveValue(link('good_video1'));
  await page.getByRole('button', { name: t('yt_download'), exact: true }).click();
  await expect(job(page)).toContainText(t('yt_done').split('{title}')[1]);
  await expect(field).toHaveValue('');
  await expect(want).toHaveValue('1080');

  // Of no use where the video itself is the reason; with the way to Settings where both may help.
  for (const [id, code, buttons] of [['private_vid', 'private', 0], ['av1only_vid', 'no_h264', 1], ['huge_video_', 'too_big', 0], ['strange_vid', 'failed', 2]]) {
    await ask(page, t, id);
    await expect(job(page)).toContainText(t(`yt_err_${code}`));
    await expect(job(page).locator('.yt-buttons button')).toHaveCount(buttons);
    await expect(field).toHaveValue(link(id));
  }
  expect(await clippedIn(page, '.media-kinds ~ .panel-pad')).toEqual([]);
  await evidence(page, ti, 'youtube-again-settings');
});

test('trouble is said in plain words', async ({ page, api, lang, t }, ti) => {
  await getProgram(api);
  await openLink(page, lang, t);
  for (const [id, code] of [['https://vimeo.com/76979871', 'bad_link'], ['private_vid', 'private'], ['av1only_vid', 'no_h264'], ['strange_vid', 'failed']]) {
    await ask(page, t, id);
    await expect(job(page)).toContainText(t(`yt_err_${code}`));
    await expect(job(page)).not.toContainText('ERROR');
    await expect(job(page).getByRole('button', { name: t('yt_set_up') })).toHaveCount(['failed', 'no_h264'].includes(code) ? 1 : 0);
    await evidence(page, ti, `youtube-${code}`);
  }
  await ask(page, t, 'small_video');
  await expect(job(page)).toContainText(t('yt_small').replace('{n}', '360'));
  await evidence(page, ti, 'youtube-small');
});

test('the quality, and yt-dlp’s own options', async ({ page, api, lang, t }, ti) => {
  await openConsole(page, lang);
  const card = page.locator('[data-youtube]');
  const quality = card.getByLabel(t('yt_quality'));
  const options = card.getByLabel(t('yt_options'));
  const settings = async () => {
    const { lines, options } = (await api.get('/api/youtube/program')).settings;
    return { lines, options };
  };
  const open = async () => {
    await page.keyboard.press('Control+Comma');
    await page.locator('.dlg-nav button[data-tab="integrations"]').click();
  };
  await open();
  await expect(card).toContainText(t('yt_program_none'));
  await expect(options).toHaveCount(0);
  await page.keyboard.press('Escape');
  await getProgram(api);
  await open();
  await expect(quality).toHaveValue('1080');
  await expect(options).toBeHidden();
  await card.getByText(t('settings_advanced'), { exact: true }).click();
  expect(await clippedIn(page, '[data-youtube]')).toEqual([]);
  await evidence(page, ti, 'youtube-options');

  // Two choices one after the other, the first one slow to arrive: the last one stays.
  await page.route('**/api/youtube/settings', async (r) => {
    if (r.request().postDataJSON().lines === 480) await new Promise((go) => setTimeout(go, 500));
    await r.continue();
  });
  await quality.selectOption('480');
  await quality.selectOption('1080');
  await page.waitForTimeout(900);
  expect((await settings()).lines).toBe(1080);
  await page.unroute('**/api/youtube/settings');

  // What is refused is named at once, and the dialog doesn't close on it unasked.
  await options.fill('--limit-rate 2M --exec "rm x"');
  await options.press('Enter');
  const refused = t('opt_not_here').replace('{option}', '--exec');
  await expect(card.getByRole('alert')).toHaveText(refused);
  await expect(card).toContainText('--limit-rate --throttled-rate');
  await quality.selectOption('720');
  await expect.poll(settings).toEqual({ lines: 720, options: '' });
  await expect(card.getByRole('alert')).toHaveText(refused);
  await evidence(page, ti, 'youtube-options-refused');
  await page.keyboard.press('Escape');
  await expect(page.getByText(t('settings_leave_unsaved'))).toBeVisible();
  await page.getByRole('button', { name: t('ask_keep_editing') }).click();

  await options.fill('--limit-rate 2M --proxy http://10.0.0.7:8080');
  await page.keyboard.press('Escape');
  await expect(card).toHaveCount(0);
  expect(await settings()).toEqual({ lines: 720, options: '--limit-rate 2M --proxy http://10.0.0.7:8080' });

  // A download that fails says that they are set, and Settings is a press away.
  await openLink(page, lang, t);
  await ask(page, t, 'good_video1');
  await expect(job(page)).toContainText(t('yt_err_offline'));
  await expect(job(page)).toContainText(t('yt_options_set'));
  await evidence(page, ti, 'youtube-options-failed');
  await job(page).getByRole('button', { name: t('yt_set_up') }).click();
  await expect(options).toBeVisible();
  await options.fill('--impersonate chrome');
  await options.press('Enter');
  await expect.poll(settings).toEqual({ lines: 720, options: '--impersonate chrome' });
  await page.keyboard.press('Escape');
  await ask(page, t, 'good_video1');
  await expect(job(page)).toContainText(t('yt_err_option').replace('{why}', ' (--impersonate)'));
  expect(await clippedIn(page, '.media-kinds ~ .panel-pad')).toEqual([]);
});

test('the format, and how it connects', async ({ page, api, lang, t }, ti) => {
  await getProgram(api);
  await openConsole(page, lang);
  await page.keyboard.press('Control+Comma');
  await page.locator('.dlg-nav button[data-tab="integrations"]').click();
  const card = page.locator('[data-youtube]');
  const settings = async () => (await api.get('/api/youtube/program')).settings;
  const quality = card.getByLabel(t('yt_quality'));
  const best = () => quality.locator('option').first().textContent();
  expect(await best()).toBe('1080p');
  await card.getByLabel(t('yt_format')).selectOption('vp9');
  await expect(card).toContainText(t('yt_format_hint'));
  expect(await best()).toBe('2160p');
  await quality.selectOption('1440');
  await card.getByLabel(t('yt_rate')).selectOption('2');
  await card.getByLabel(t('yt_cookies')).selectOption('firefox');
  await card.getByText(t('settings_advanced'), { exact: true }).click();
  await card.getByLabel(t('yt_ipv4')).check();
  const proxy = card.getByLabel(t('yt_proxy'));
  await proxy.fill('not one');
  await proxy.press('Enter');
  await expect(card.getByRole('alert')).toHaveText(t('opt_proxy'));
  expect(await clippedIn(page, '[data-youtube]')).toEqual([]);
  await evidence(page, ti, 'youtube-format');
  await proxy.fill('http://10.0.0.1:8080');
  await proxy.press('Enter');
  await expect.poll(settings).toEqual({ format: 'vp9', lines: 1440, rate: 2, cookies: 'firefox', ipv4: true, proxy: 'http://10.0.0.1:8080', options: '' });
  // H.264 has no more than 1080.
  await card.getByLabel(t('yt_format')).selectOption('h264');
  await proxy.fill('');
  await proxy.press('Enter');
  await expect.poll(settings).toMatchObject({ format: 'h264', lines: 1080, proxy: '' });
  await card.getByLabel(t('yt_format')).selectOption('vp9');
  await expect.poll(settings).toMatchObject({ format: 'vp9' });
  await page.keyboard.press('Escape');

  await openLink(page, lang, t);
  await ask(page, t, 'good_video1');
  await expect(page.getByPlaceholder(t('media_path'), { exact: true })).toHaveValue(/good_video1.*\.webm$/);
});

test('for one download: another quality, or only the sound', async ({ page, api, lang, t }, ti) => {
  await getProgram(api);
  await api.post('/api/youtube/settings', { lines: 720 });
  await openLink(page, lang, t);
  const want = page.getByRole('combobox', { name: t('yt_want') });
  const path1 = page.getByPlaceholder(t('media_path'), { exact: true });
  const row = page.locator('.lib-list .lib-row.selected');
  await expect(want).toHaveValue('720');
  expect(await clippedIn(page, '.media-kinds ~ .panel-pad')).toEqual([]);

  await want.selectOption('480');
  await ask(page, t, 'small_video');
  await expect(job(page)).toContainText(t('yt_small').replace('{n}', '360'));
  // Only that one time.
  await expect(want).toHaveValue('720');

  await want.selectOption('sound');
  await evidence(page, ti, 'youtube-want-sound');
  await ask(page, t, 'good_video1');
  await expect(path1).toHaveValue(/good_video1.*\.m4a$/);
  await expect(row).toContainText('.m4a');
  await expect(want).toHaveValue('720');
  await evidence(page, ti, 'youtube-sound');
  const sound = await path1.inputValue();
  const playable = await api.post('/api/mpv/play', { path: sound, loop_file: false, audio_only: true }).then(() => true, () => false);
  if (playable) {
    await api.waitState((x) => x.mpv.playing && x.mpv.duration > 5.9 && x.mpv.duration < 6.1, 'the length of the sound');
    await api.post('/api/mpv/seek', { seconds: 3 });
    await api.waitState((x) => x.mpv.position >= 3, 'a place in it');
    await api.post('/api/mpv/stop');
  }
  // It is music: to be had for a playlist.
  expect((await api.get('/api/media/library')).find((m) => m.path === sound).kind).toBe('audio');

  // The video of the same link is another file, and a second time nothing is downloaded.
  await ask(page, t, 'good_video1');
  await expect(path1).toHaveValue(/good_video1.*\.mp4$/);
  expect((await api.get('/api/youtube')).job.lines).toBe(720);
  await want.selectOption('1080');
  await ask(page, t, 'good_video1');
  await expect(job(page)).toContainText(t('yt_kept').split('{title}')[1]);
  await expect(job(page)).toContainText(t('yt_kept_hint'));
  await evidence(page, ti, 'youtube-kept');
});

test('what one console does with its messages leaves the other alone', async ({ page, api, lang, t, context }) => {
  await getProgram(api);
  await openLink(page, lang, t);
  await ask(page, t, 'private_vid');
  await expect(job(page)).toContainText(t('yt_err_private'));
  // Another one is under way since: putting the old message away here doesn't stop it.
  await api.post('/api/youtube', { link: link('steady_vid_') });
  await job(page).getByTitle(t('close')).click();
  await expect(job(page)).toHaveCount(0);
  expect((await api.get('/api/youtube')).job.phase).not.toBe('failed');

  // Asking for one now shows the other's, and that one isn't taken for the one asked for here.
  await ask(page, t, 'good_video1');
  await expect(job(page).locator('progress')).toBeVisible();
  await expect(job(page)).toHaveText(new RegExp(t('yt_done').split('{title}')[1]), { timeout: 15_000 });
  await expect(page.getByPlaceholder(t('media_path'), { exact: true })).toHaveValue('');
  await expect(job(page).getByRole('button', { name: t('yt_show') })).toBeVisible();
  await expect(page.getByPlaceholder(t('yt_link'))).toHaveValue(link('good_video1'));

  // A device that may not download can't put a message away for all, but it can for itself.
  const phone = await context.newPage();
  const { job: done } = await api.get('/api/youtube');
  await phone.route('**/api/youtube', (r) => r.fulfill({ json: { ready: true, allowed: false, job: done } }));
  await phone.route('**/api/youtube/cancel', (r) => r.fulfill({ status: 403, body: 'not_allowed' }));
  await openLink(phone, lang, t);
  await job(phone).getByTitle(t('close')).click();
  await expect(job(phone)).toHaveCount(0);
});

test('slow answers: one press is one download, and an old answer changes nothing', async ({ page, api, lang, t }) => {
  await getProgram(api);
  let letGo;
  const held = new Promise((r) => (letGo = r));
  let looks = 0;
  let asked = 0;
  await page.route('**/api/youtube', async (r) => {
    if (r.request().method() === 'POST') {
      asked += 1;
      await page.waitForTimeout(500);
      return r.continue();
    }
    const first = looks++ === 0;
    const answer = await r.fetch();
    if (first) await held;
    return r.fulfill({ response: answer });
  });
  await openLink(page, lang, t);
  await page.getByPlaceholder(t('yt_link')).fill(link('private_vid'));
  for (let i = 0; i < 3; i++) await page.getByPlaceholder(t('yt_link')).press('Enter');
  await expect(job(page)).toContainText(t('yt_err_private'));
  expect(asked).toBe(1);
  const late = page.waitForResponse('**/api/youtube');
  letGo();
  await late;
  await page.waitForTimeout(200);
  await expect(job(page)).toContainText(t('yt_err_private'));
});
