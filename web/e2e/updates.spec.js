// "A new version is out": the notice in the console's menu bar, Help > About and the switch in
// Settings > General, with a stand-in for GitHub (e2e/server.mjs).
import { test, expect, clippedIn, evidence, githubRelease, githubRequests, openConsole, openMenu } from './helpers.js';

test.beforeEach(({}, ti) => test.skip(!ti.project.name.endsWith('1280'), 'behaviour: once per language'));
test.afterEach(() => githubRelease(null));

const NOTES = `## Български

- **Видеото се държи като песните.** От раздел „Медия“ то минава през Преглед и На живо и спира, когато пуснете нещо друго или натиснете „Изчисти всичко“. Черно, Тема и Плот вече го закриват. Ако екранът е на Черно, при пускане на видео се чува само звукът, докато не върнете картината.
- **Музиката** от раздел „Медия“ продължава да свири, докато сменяте песните.
- <img src=x onerror="document.title='broken'"> е текст.
- Четвърто.

## English

- **Videos behave like songs.** From the Media tab they go through Preview and Live, and stop when something else goes live or you press Clear All. Black, Theme and Desktop now cover them. If the screen is on Black, a video you start is only heard until you bring the picture back.
- **Music** from the Media tab keeps playing while you change songs.
- <img src=x onerror="document.title='broken'"> is text.
- A fourth.
`;
const release = (version, more = {}) => ({ tag_name: `v${version}`, draft: false, prerelease: false, body: NOTES, html_url: 'https://example.com/', ...more });

const chip = (page) => page.locator('.menubar .update-notice');
const popover = (page) => page.locator('.ow-popover');
/** The console's own look, a few seconds after it opens, has been answered. */
const lookedAt = (page) => page.waitForResponse((r) => r.url().endsWith('/api/updates/check'), { timeout: 10_000 });

async function openAbout(page, t) {
  const dd = await openMenu(page, 4);
  await dd.locator('button', { hasText: t('about_app') }).click();
  return page.locator('[role="dialog"]');
}

test('the notice: beside the live slide, in the console only, hidden for one version', async ({ page, api, lang, t, context }, ti) => {
  githubRelease(release('99.0.10'));
  await api.addSongs('Amazing Grace', 'Велик е Бог');
  await api.goLive(1, 1);
  await openConsole(page, lang);
  const text = t('up_notice').replace('{v}', '99.0.10');
  await expect(chip(page)).toHaveText(text, { timeout: 10_000 });

  // In the menu bar: over no panel and no button.
  const bar = await page.locator('.menubar').boundingBox();
  const box = await chip(page).boundingBox();
  expect(box.y >= bar.y && box.y + box.height <= bar.y + bar.height && box.x + box.width <= bar.x + bar.width).toBe(true);
  expect(await clippedIn(page, '.menubar')).toEqual([]);
  await expect(popover(page)).toHaveCount(0);
  await evidence(page, ti, 'update-notice');

  // GitHub learns the program's name and version, and was asked once, also by a second console.
  const [asked] = githubRequests();
  const { version } = await api.get('/api/info');
  expect(asked.headers['user-agent']).toBe(`OpenWorship/${version}`);
  expect(Object.keys(asked.headers).sort()).toEqual(['accept', 'host', 'user-agent']);
  const second = await context.newPage();
  await openConsole(second, lang);
  await expect(chip(second)).toHaveText(text, { timeout: 10_000 });
  expect(githubRequests()).toHaveLength(1);
  // Nowhere else.
  const others = await Promise.all(
    ['/display', '/stage', '/obs', '/remote'].map(async (path) => {
      const other = await context.newPage();
      const calls = [];
      other.on('request', (r) => calls.push(r.url()));
      await other.goto(path);
      return { other, calls };
    })
  );
  await page.waitForTimeout(4000);
  for (const { other, calls } of others) {
    await expect(other.locator('body')).not.toContainText('99.0.10');
    expect(calls.filter((u) => u.includes('/api/updates'))).toEqual([]);
    await other.close();
  }
  await second.close();

  // What is new, as text and in this language; the live slide stays as it is.
  await chip(page).click();
  await expect(popover(page).locator('li')).toHaveCount(3);
  await expect(popover(page).locator('li').first()).toContainText(lang === 'bg' ? 'Видеото се държи като песните. От' : 'Videos behave like songs. From');
  await expect(popover(page).locator('li').nth(2)).toContainText('<img src=x onerror=');
  expect(await page.title()).not.toContain('broken');
  expect(await clippedIn(page, '.ow-popover')).toEqual([]);
  await evidence(page, ti, 'update-popover');
  expect((await api.state()).layers.slide.slide_index).toBe(1);

  // Hidden, also after a reload; the next version shows again.
  await popover(page).getByRole('button', { name: t('up_hide') }).click();
  await expect(chip(page)).toHaveCount(0);
  await expect(popover(page)).toHaveCount(0);
  let look = lookedAt(page);
  await page.reload();
  expect(await (await look).json()).toMatchObject({ latest: { version: '99.0.10' }, dismissed: true });
  await page.waitForTimeout(200);
  await expect(chip(page)).toHaveCount(0);
  githubRelease(release('99.0.11'));
  await page.reload();
  await expect(chip(page)).toHaveText(t('up_notice').replace('{v}', '99.0.11'), { timeout: 10_000 });
});

test('the download page opens in the browser, and only our own', async ({ page, lang, t, context }) => {
  await context.route('https://**', (r) => r.fulfill({ contentType: 'text/html', body: 'download' }));
  githubRelease(release('99.0.10'));
  await openConsole(page, lang);
  await chip(page).click({ timeout: 10_000 });
  const opened = context.waitForEvent('page');
  await popover(page).getByRole('button', { name: t('up_download') }).click();
  expect((await opened).url()).toBe(`https://openworship.hopeforthebalkans.org/?lang=${lang}`);
});

test('trouble with GitHub: nothing from the automatic check, a sentence from the button', async ({ page, api, lang, t }, ti) => {
  githubRelease({ status: 403, body: '{"message":"rate limit"}' });
  const look = lookedAt(page);
  await openConsole(page, lang);
  expect((await look).status()).toBe(200);
  await page.waitForTimeout(200);
  await expect(chip(page)).toHaveCount(0);
  await expect(page.locator('[role="status"]')).toHaveCount(0);

  const about = await openAbout(page, t);
  await expect(about).toContainText(`${t('up_version')} ${(await api.get('/api/info')).version}`);
  const button = about.getByRole('button', { name: t('up_check') });
  await button.click();
  await expect(about.locator('[role="status"]')).toHaveText(t('up_err_rate_limited'));
  expect(await clippedIn(page, '[role="dialog"]')).toEqual([]);
  await evidence(page, ti, 'about-limited');

  githubRelease({ status: 200, body: '<html>Log in to the Wi-Fi</html>' });
  await button.click();
  await expect(about.locator('[role="status"]')).toHaveText(t('up_err_bad_answer'));

  // A trial version is not offered.
  githubRelease(release('99.0.10', { prerelease: true }));
  await button.click();
  await expect(about.locator('[role="status"]')).toHaveText(t('up_newest'));

  githubRelease(release('99.0.10'));
  await button.click();
  await expect(about.locator('.newer')).toContainText('OpenWorship 99.0.10');
  await expect(about.locator('[role="status"]')).toHaveText('');
  expect(await clippedIn(page, '[role="dialog"]')).toEqual([]);
  await evidence(page, ti, 'about-newer');
});

test('switched off in Settings > General: GitHub is not asked', async ({ page, api, lang, t }) => {
  githubRelease(release('99.0.10'));
  await openConsole(page, lang);
  await expect(chip(page)).toBeVisible({ timeout: 10_000 });
  await page.keyboard.press('Control+Comma');
  const sw = page.locator('.dlg-window label.ow-row').filter({ hasText: t('settings_check_updates') }).locator('input');
  await expect(sw).toBeChecked();
  await sw.uncheck();
  await expect(chip(page)).toHaveCount(0);
  await expect.poll(async () => (await api.settings()).check_updates).toBe(false);

  githubRelease(release('99.0.11'));
  await page.reload();
  await page.waitForTimeout(4000);
  await expect(chip(page)).toHaveCount(0);
  expect((await api.post('/api/updates/check')).latest).toBe(null);
  expect(githubRequests()).toEqual([]);
  // The button still asks.
  const about = await openAbout(page, t);
  await about.getByRole('button', { name: t('up_check') }).click();
  await expect(about.locator('.newer')).toContainText('99.0.11');
  await expect(chip(page)).toHaveCount(0);
});
