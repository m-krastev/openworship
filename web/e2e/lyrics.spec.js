// The public page /lyrics on a phone: switched on in Settings, follows the projector's words.
import { test, expect, openConsole, evidence } from './helpers.js';

test.afterEach(({ api }) => api.put('/api/auth/lyrics', { on: false }));

const PHONE = { width: 390, height: 780 };

async function phone(browser, baseURL, before) {
  const context = await browser.newContext({ viewport: PHONE, isMobile: true, hasTouch: true, colorScheme: 'dark' });
  if (before) await context.addInitScript(before);
  const page = await context.newPage();
  await page.goto(`${baseURL}/lyrics`);
  return page;
}

test('lyrics: off until switched on in Settings, with its address and QR code', async ({ page, request, lang, t }, ti) => {
  expect((await request.get('/lyrics')).status()).toBe(404);
  await openConsole(page, lang);
  await page.keyboard.press('Control+Comma');
  await page.locator('.dlg-nav button[data-tab="network"]').click();
  const toggle = page.getByTestId('lyrics-switch');
  await expect(toggle).not.toBeChecked();
  await toggle.click();
  await expect(toggle).toBeChecked();
  const box = page.locator('.lyrics-qr');
  await expect(box.locator('code')).toHaveText(/^http:\/\/[\d.]+:\d+\/lyrics$/);
  await expect.poll(() => box.locator('img').evaluate((i) => i.naturalWidth)).toBeGreaterThan(100);
  await expect(page.getByText(t('lyr_no_password'))).toBeVisible();
  await box.scrollIntoViewIfNeeded();
  await evidence(page, ti, 'lyrics-setting');
  expect((await request.get('/lyrics')).status()).toBe(200);
  await toggle.click();
  await expect(box).toHaveCount(0);
  expect((await request.get('/lyrics')).status()).toBe(404);
});

test('lyrics: a phone follows the slide; size, light or dark and the whole song', async ({ api, browser, baseURL }, ti) => {
  await api.put('/api/auth/lyrics', { on: true });
  const song = await api.songByTitle('Велик е Бог');
  const page = await phone(browser, baseURL, () => {
    window.locks = 0;
    Object.defineProperty(navigator, 'wakeLock', { value: { request: async () => ({ released: !++window.locks }) } });
  });
  const words = page.locator('#words');
  await expect(words.locator('.wait')).toBeVisible();
  expect(await page.evaluate(() => window.locks)).toBe(1);

  await api.post('/api/live', { item: song, slide_index: 0 });
  const line = (i) => song.slides[i].text.split('\n')[0].replace(/\{[^}]*\}/g, '').trim();
  await expect(words).toContainText(line(0));
  await expect(words.locator('p')).toHaveCount(1);
  await expect(page.locator('#footer')).toContainText(song.slides[0].footer.split('\n')[0].trim());
  await evidence(page, ti, 'lyrics-phone');
  await api.post('/api/live/slide/1');
  await expect(words).toContainText(line(1));

  const size = () => words.evaluate((el) => parseFloat(getComputedStyle(el).fontSize));
  const before = await size();
  await page.locator('#larger').tap();
  await page.locator('#larger').tap();
  expect(await size()).toBeGreaterThan(before + 8);
  const dark = await page.evaluate(() => getComputedStyle(document.documentElement).backgroundColor);
  await page.locator('#theme').tap();
  expect(await page.evaluate(() => getComputedStyle(document.documentElement).backgroundColor)).not.toBe(dark);
  await page.locator('#whole').tap();
  await expect(words.locator('p')).toHaveCount(song.slides.length);
  await expect(words.locator('.now')).toContainText(line(1));
  await evidence(page, ti, 'lyrics-phone-whole');

  // Kept on the phone.
  const now = await size();
  await page.reload();
  await expect(words.locator('.now')).toContainText(line(1));
  expect(await size()).toBe(now);
  await expect(page.locator('html')).not.toHaveClass(/dark/);
  await api.post(`/api/live/slide/${song.slides.length - 1}`);
  await expect(words.locator('p').last()).toHaveClass('now');
  await expect(words.locator('.now')).toBeInViewport();
  // No sideways scrolling at the largest size.
  for (let i = 0; i < 6; i++) await page.locator('#larger').tap({ force: true });
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(PHONE.width);

  // Blanked: nothing. Back: the words again.
  await api.mask('black');
  await expect(words.locator('.wait')).toBeVisible();
  await expect(page.locator('#footer')).toHaveText('');
  await api.mask('normal');
  await expect(words.locator('.now')).toContainText(line(song.slides.length - 1));
  await page.context().close();
});

test('lyrics: a lost connection takes the words away and comes back by itself', async ({ api, browser, baseURL }) => {
  test.slow();
  await api.put('/api/auth/lyrics', { on: true });
  await api.post('/api/live', { item: await api.songByTitle('Велик е Бог'), slide_index: 0 });
  const page = await phone(browser, baseURL);
  await expect(page.locator('.now')).toHaveCount(1);
  await api.put('/api/auth/lyrics', { on: false });
  await expect(page.locator('#offline')).toBeVisible({ timeout: 10000 });
  await expect(page.locator('.now')).toHaveCount(0);
  await api.put('/api/auth/lyrics', { on: true });
  await expect(page.locator('.now')).toHaveCount(1, { timeout: 30000 });
  await expect(page.locator('#offline')).toBeHidden();
  await page.context().close();
});
