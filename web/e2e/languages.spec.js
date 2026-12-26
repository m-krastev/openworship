// The languages with a file of their own (web/src/lib/locales/): the console, Settings, the song editor,
// the phone remote, the login page and the stage view have room for their texts. Every other test runs in English and Bulgarian.
import fs from 'node:fs';
import http from 'node:http';
import { test, expect, chooseLayout, clippedIn, evidence, openMenu } from './helpers.js';

const texts = (id) => JSON.parse(fs.readFileSync(new URL(`../src/lib/locales/${id}.json`, import.meta.url), 'utf8'));

/** What `clippedIn` leaves out: hints in empty fields, and buttons whose text takes a line too many. */
const alsoCut = (page, root) =>
  page.evaluate((rootSel) => {
    const bad = new Set();
    const ctx = document.createElement('canvas').getContext('2d');
    for (const r of document.querySelectorAll(rootSel)) {
      for (const el of r.querySelectorAll('input[placeholder]')) {
        const cs = getComputedStyle(el);
        ctx.font = `${cs.fontWeight} ${cs.fontSize} ${cs.fontFamily}`;
        const over = ctx.measureText(el.placeholder).width - (el.clientWidth - parseFloat(cs.paddingLeft) - parseFloat(cs.paddingRight));
        if (el.clientWidth && over > 1) bad.add(`hint "${el.placeholder}": ${Math.round(over)}px too long`);
      }
      for (const el of r.querySelectorAll('button')) {
        if (el.clientHeight && el.scrollHeight > el.clientHeight + 2) bad.add(`button "${el.textContent.trim()}": too tall`);
      }
      // Shortened with "…" and a tooltip: fine for a song's title, not for the tabs themselves.
      for (const el of r.querySelectorAll('.media-kinds *')) {
        if (!el.children.length && el.scrollWidth > el.clientWidth && getComputedStyle(el).textOverflow === 'ellipsis') bad.add(`"${el.textContent.trim()}": shortened`);
      }
    }
    return [...bad];
  }, root);

test.beforeEach(({}, ti) => test.skip(ti.project.name !== 'en-1280', 'once: the test sets the language itself'));

for (const id of ['de', 'es', 'fr', 'pl', 'pt-BR', 'ro', 'ru']) {
  test(`${id}: nothing cut off in the console, Settings, the song editor and on the phone`, async ({ page, api }, ti) => {
    const t = texts(id);
    const bad = {};
    const check = async (where, root = 'body') => {
      const found = [...(await clippedIn(page, root)), ...(await alsoCut(page, root))];
      if (found.length) bad[where] = found;
      await evidence(page, ti, `${id}-${where}`);
    };
    await api.patchSettings({ language: id });
    await api.addSongs('Amazing Grace');
    await api.goLive(0);
    // The first menu ever drawn is in the language: no moment of English.
    await page.addInitScript(() => {
      new MutationObserver(() => {
        window.firstMenu ??= document.querySelector('.menubar .menu-trigger')?.textContent.trim();
      }).observe(document, { childList: true, subtree: true });
    });
    await page.goto('/control');
    await expect(page.locator('.status-dot.online')).toHaveCount(1);
    expect(await page.evaluate(() => window.firstMenu)).toBe(t.menu_file);
    await expect(page.locator('html')).toHaveAttribute('lang', id);
    const PANELS = '.menubar, .panel, .show-side, .show-mid, .show-left, .section-bar, .deck-toolbar, .lib-toolbar';
    await check('console', PANELS);
    for (const [n, tab] of (await page.locator('.library-panel .tabs button').all()).entries()) {
      await tab.click();
      await check(`library-${n}`, '.library-panel');
    }
    await page.locator('.library-panel .tabs button').first().click();
    for (let n = 0; n < 5; n++) {
      await openMenu(page, n);
      await check(`menu-${n}`, '.dropdown');
      await page.keyboard.press('Escape');
    }

    await chooseLayout(page, 'show');
    await check('show', PANELS);
    await chooseLayout(page, 'classic');

    await page.keyboard.press('Control+Comma');
    for (const tab of await page.locator('.dlg-window .dlg-nav button').all()) {
      await tab.click();
      await check(`settings-${await tab.getAttribute('data-tab')}`, '.dlg-window');
    }
    await page.keyboard.press('Escape');
    await expect(page.locator('.dlg-window')).toHaveCount(0);

    await page.locator('.library-panel .lib-toolbar .icon-btn').first().click(); // New song
    for (const tab of await page.locator('.ed-window .ed-tabs button').all()) {
      await tab.click();
      await check(`editor-${await tab.evaluate((el) => [...el.parentElement.children].indexOf(el))}`, '.ed-window');
    }

    await page.setViewportSize({ width: 390, height: 844 });
    await page.goto('/remote');
    await expect(page.locator('body')).toContainText('Amazing Grace');
    for (const [n, tab] of (await page.locator('nav.tabs button').all()).entries()) {
      await tab.click();
      await check(`remote-${n}`);
    }
    // Shown to others in the network only; sent on to the console here.
    await page.route('**/api/auth/status', (r) => r.fulfill({ json: { logged_in: false, password_set: true, language: id } }));
    await page.goto('/login');
    await expect(page.locator('select')).toHaveValue(id);
    await check('login');
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.goto('/stage');
    await expect(page.locator('body')).toContainText('Amazing grace');
    await check('stage');
    expect(bad).toEqual({});
  });
}

for (const id of ['de', 'es', 'fr', 'pl', 'pt-BR', 'ro', 'ru']) {
  test(`${id}: nothing cut off about YouTube, web pages and /lyrics`, async ({ page, api }, ti) => {
    const t = texts(id);
    const bad = {};
    const check = async (where, root) => {
      const found = [...(await clippedIn(page, root)), ...(await alsoCut(page, root))];
      if (found.length) bad[where] = found;
      await evidence(page, ti, `${id}-${where}`);
    };
    // A site that doesn't let its page be shown in the slides: the most there is to say.
    const site = http.createServer((req, res) => {
      res.writeHead(200, { 'Content-Type': 'text/html', 'X-Frame-Options': 'DENY' }).end('<title>Page</title>');
    });
    await new Promise((r) => site.listen(0, '127.0.0.1', r));
    const url = `http://127.0.0.1:${site.address().port}/`;
    try {
      let youtube = { ready: true, allowed: true, lines: 1080, job: null };
      await page.route('**/api/youtube', (r) => r.fulfill({ json: youtube }));
      await api.patchSettings({ language: id });
      const item = await api.post('/api/web/item', { url, window: false, title: '' });
      await api.post('/api/live', { item, slide_index: 0 });
      await page.goto('/control');
      await expect(page.locator('.live-panel .web-notice')).toContainText(t.web_why_refuses);
      await check('web-live', '.live-panel');

      await page.locator('.library-panel').getByTitle(t.custom_slides, { exact: true }).click();
      await check('web-new', '.library-panel');
      await page.locator('.web-page-new').click();
      const dialog = page.locator('.web-dialog');
      const twoLines = async (what) => {
        const [h, line] = await dialog.locator('.web-says').evaluate((el) => [el.offsetHeight, parseFloat(getComputedStyle(el).lineHeight)]);
        if (h > 2 * line + 1) bad[what] = [`${Math.round(h / line)} lines: what is below moves`];
      };
      await dialog.locator('input').first().fill(url);
      await page.route('**/api/web/check', (r) => r.fulfill({ json: { url, title: '', status: 403, embeds: null, why: null } }), { times: 1 });
      await dialog.locator('.web-check').click();
      await expect(dialog.locator('.web-says')).toHaveText(t.web_found_refused.replace('{status}', '403'));
      await twoLines('web_found_refused');
      await dialog.locator('.web-check').click();
      await expect(dialog.locator('.web-says')).toHaveText(t.web_found_window);
      await twoLines('web_found_window');
      await check('web-dialog', '.web-dialog');
      await dialog.getByRole('button', { name: t.web_way_slides, exact: true }).click();
      await expect(dialog.locator('.hint')).toHaveText(t.web_way_slides_refused);
      await page.keyboard.press('Escape');

      const media = page.locator('.library-panel').getByTitle(t.media_tab, { exact: true });
      const again = async (next) => {
        youtube = { ...youtube, ...next };
        await page.locator('.library-panel .tabs button').first().click();
        await media.click();
      };
      await media.click();
      await page.getByRole('button', { name: 'YouTube…' }).click();
      await expect(page.getByPlaceholder(t.yt_link)).toBeVisible();
      await check('youtube-link', '.library-panel');
      const job = page.locator('.library-panel .yt-job');
      await again({ job: { phase: 'failed', error: 'failed' } });
      await expect(job).toContainText(t.yt_err_failed);
      await check('youtube-failed', '.library-panel');
      await again({ job: { phase: 'failed', error: 'no_h264' } });
      await expect(job).toContainText(t.yt_err_no_h264);
      await check('youtube-no-h264', '.library-panel');
      await again({ job: { phase: 'failed', error: 'offline', options: true } });
      await expect(job).toContainText(t.yt_options_set);
      await check('youtube-options-failed', '.library-panel');
      youtube = { ...youtube, id: 1, job: { id: 1, phase: 'failed', error: 'failed', options: true } };
      await page.getByPlaceholder(t.yt_link).fill('https://youtu.be/dQw4w9WgXcQ');
      await page.getByRole('button', { name: t.yt_download, exact: true }).click();
      await expect(job.getByRole('button', { name: t.yt_again })).toBeVisible();
      await check('youtube-again', '.library-panel');
      await again({ job: { phase: 'done', title: 'Amazing Grace', path: '/a.mp4', kept: true } });
      await expect(job).toContainText(t.yt_kept_hint);
      await check('youtube-kept', '.library-panel');
      await again({ job: { phase: 'done', title: 'Amazing Grace', small: true, lines: 360 } });
      await expect(job).toContainText(t.yt_small.replace('{n}', '360'));
      await check('youtube-small', '.library-panel');
      await again({ job: { phase: 'looking' } });
      await expect(job).toContainText(t.yt_looking);
      await check('youtube-looking', '.library-panel');
      await again({ job: { phase: 'downloading', title: 'Amazing Grace', bytes: 112e6, total: 245e6 } });
      await expect(job).toContainText(t.yt_mb_of.replace('{n}', '112').replace('{all}', '245'));
      await check('youtube-running', '.library-panel');
      youtube = { ready: false, allowed: true, job: null };

      await page.keyboard.press('Control+Comma');
      await page.locator('.dlg-nav button[data-tab="integrations"]').click();
      const card = page.locator('[data-youtube]');
      await expect(card).toContainText(t.yt_program_none);
      await card.scrollIntoViewIfNeeded();
      await check('youtube-settings', '.dlg-window');
      const program = { found: { path: '/yt-dlp', version: '2026.12.12', old: false, runtime: true }, megabytes: 26, settings: { lines: 1080, options: '' } };
      await page.route('**/api/youtube/program', (r) => r.fulfill({ json: program }));
      await page.locator('.dlg-nav button[data-tab="network"]').click();
      await page.locator('.dlg-nav button[data-tab="integrations"]').click();
      await expect(card).toContainText(t.yt_options_hint);
      await card.getByText(t.settings_advanced, { exact: true }).click();
      await check('youtube-options', '.dlg-window');
      await card.locator('input').fill('--cookies cookies.txt');
      await card.locator('input').press('Enter');
      await expect(card).toContainText(t.opt_no_file.replace('{option}', '--cookies'));
      await check('youtube-options-refused', '.dlg-window');
      await card.locator('input').fill('');
      await page.locator('.dlg-nav button[data-tab="network"]').click();
      await page.getByTestId('lyrics-switch').click();
      await expect(page.getByText(t.lyr_qr_hint)).toBeVisible();
      await page.getByText(t.lyr_qr_hint).scrollIntoViewIfNeeded();
      await check('lyrics-settings', '.dlg-window');

      // The page for the hall has a small table of its own (web/lyrics.html).
      await page.setViewportSize({ width: 390, height: 844 });
      await page.goto('/lyrics');
      await expect(page.locator('html')).toHaveAttribute('lang', id);
      await expect(page.locator('#words .wait')).not.toHaveText('The words appear here when they are on the screen.');
      await check('lyrics', 'body');
    } finally {
      site.closeAllConnections();
      site.close();
      await api.put('/api/auth/lyrics', { on: false });
      await api.post('/api/live/clear').catch(() => {});
    }
    expect(bad).toEqual({});
  });
}

test('another language chosen in Settings is there at once', async ({ page, api }) => {
  await page.goto('/control');
  await page.keyboard.press('Control+Comma');
  await page.locator('.dlg-window select').first().selectOption('ru');
  await expect(page.locator('.menubar .menu-trigger').first()).toHaveText(texts('ru').menu_file);
  await expect.poll(async () => (await api.get('/api/settings')).language).toBe('ru');
});

test('the login page stays in the language chosen last', async ({ page }) => {
  await page.route('**/api/auth/status', (r) => r.fulfill({ json: { logged_in: false, password_set: true } }));
  let slow;
  await page.route('**/assets/ru-*.js', async (r) => {
    await new Promise((go) => (slow = go));
    await r.continue();
  });
  await page.goto('/login');
  const choice = page.locator('.langs select');
  await choice.selectOption('ru');
  await expect.poll(() => !!slow).toBe(true);
  await choice.selectOption('de');
  await expect(page.locator('h1')).toHaveText(texts('de').login_title);
  const came = page.waitForResponse('**/assets/ru-*.js');
  slow();
  await (await came).finished();
  await page.waitForTimeout(200);
  await expect(page.locator('h1')).toHaveText(texts('de').login_title);
  await expect(choice).toHaveValue('de');
});

test('the phone looks up "1. Kor 13,4" as a passage, not as words', async ({ page, api }) => {
  await api.patchSettings({ language: 'de' });
  await page.goto('/remote');
  await page.locator('nav.tabs button').nth(2).click();
  await page.getByRole('button', { name: texts('de').remote_kind_bible, exact: true }).click();
  const asked = page.waitForRequest((r) => decodeURIComponent(r.url()).includes('1. Kor 13,4') || !!r.postData()?.includes('1. Kor 13,4'));
  await page.getByPlaceholder(texts('de').remote_bible_placeholder).fill('1. Kor 13,4');
  await page.keyboard.press('Enter');
  expect((await asked).url()).toContain('/lookup?ref=');
});
