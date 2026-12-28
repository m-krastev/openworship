// While a service runs: what the Next key will do, taking a mistake back, and the way back to the
// song after a passage somebody asked for.
import { test, expect, openConsole, clippedIn, evidence } from './helpers.js';

const title = (st) => st.layers.slide.item?.title ?? null;
const at = (st) => `${title(st)}/${st.layers.slide.slide_index}`;
const aside = { id: 'aside', kind: 'custom', title: 'Псалм 23', notes: '', slides: ['1', '2'].map((n) => ({ id: n, tag: n, openlp_key: null, section_type: 'other', text: `Стих ${n}`, raw_text: `Стих ${n}`, footer: null, verse_ref: null, bible_meta: null })) };

test.describe('Show', () => {
  test.use({ layout: 'show' });

  test('the card is what the Next key brings; at the end of a song it says so', async ({ page, api, lang, t }, ti) => {
    await api.addSongs('Amazing Grace', 'Велик е Бог');
    await openConsole(page, lang);
    const next = page.locator('.show-next');
    // Nothing is live: the service begins with its first item.
    await expect(next.locator('.show-next-label')).toHaveText([new RegExp(t('show_next_item'))]);
    await next.locator('.sg-card').click();
    await api.waitState((s) => at(s) === 'Amazing Grace/0', 'the first item');

    await expect(next.locator('.show-next-label')).toHaveText([new RegExp(`^\\s*${t('next_slide')}\\s*↓`)]);
    await expect(next.locator('.show-then strong')).toHaveText('Велик е Бог');
    const card = await next.locator('.sg-chip').textContent();
    await page.keyboard.press('ArrowDown');
    const st = await api.waitState((s) => at(s) === 'Amazing Grace/1', 'the next slide');
    expect(st.layers.slide.item.slides[1].tag).toBe(card);

    // The last slide: Next stays, and the card says that it is the next item of the service.
    const last = st.layers.slide.item.slides.length - 1;
    await api.post(`/api/live/slide/${last}`);
    await expect(next.locator('.show-next-label')).toHaveText([t('show_last_slide'), new RegExp(`${t('show_next_item')}\\s*(⇧|Shift\\+)↓`)]);
    await expect(next.locator('.show-next-meta strong')).toHaveText('Велик е Бог');
    expect(await clippedIn(page, '.show-side')).toEqual([]);
    await evidence(page, ti, 'next-last-slide');
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('Space');
    expect(at(await api.state())).toBe(`Amazing Grace/${last}`);

    // With the other two settings the card follows.
    await api.patchSettings({ slide_wrap_mode: 'wrap' });
    await expect(next.locator('.show-next-label')).toHaveText([new RegExp(`${t('show_next_start')}\\s*↓`)]);
    await api.patchSettings({ slide_wrap_mode: 'next_item' });
    await expect(next.locator('.show-next-label')).toHaveText([new RegExp(`${t('show_next_item')}\\s*↓`)]);
    await page.keyboard.press('ArrowDown');
    await api.waitState((s) => at(s) === 'Велик е Бог/0', 'the next item');
    await expect(next.locator('.show-next-end')).toHaveCount(0);
    await api.post(`/api/live/slide/${(await api.state()).layers.slide.item.slides.length - 1}`);
    await expect(next.locator('.show-next-label')).toHaveText([t('show_last_slide')]);
    await expect(next.locator('.show-next-end')).toHaveText(t('show_next_end'));
  });

  test('a wrong click is taken back, and the service goes on where it was', async ({ page, api, lang, t }) => {
    await api.addSongs('Amazing Grace', 'Велик е Бог', 'Хвала с акорди');
    await api.goLive(0, 1);
    await openConsole(page, lang);
    await page.locator('.show-block[data-row="2"] .sg-card').first().click();
    await api.waitState((s) => title(s) === 'Хвала с акорди', 'the wrong song');
    await expect(page.locator('.show-undo')).toContainText(t('show_undo'));
    await page.locator('.show-undo').click();
    await api.waitState((s) => at(s) === 'Amazing Grace/1' && s.active_service_index === 0, 'back');
    await expect(page.locator('.show-then strong')).toHaveText('Велик е Бог');
    await page.keyboard.press('Shift+ArrowDown');
    await api.waitState((s) => at(s) === 'Велик е Бог/0', 'the next song, not the one after it');
  });

  test('back to the song after an interruption; Black says so', async ({ page, api, lang, t }, ti) => {
    await api.addSongs('Amazing Grace', 'Велик е Бог');
    await api.goLive(1, 2);
    await openConsole(page, lang);
    const back = page.locator('.return-btn');
    await expect(back).toHaveCount(0);
    await api.post('/api/live', { item: aside, slide_index: 0 });
    await expect(back).toContainText(t('return_to').replace('{title}', 'Велик е Бог'));
    await expect(back).toContainText('V2');
    expect(await clippedIn(page, '.show-side')).toEqual([]);
    await evidence(page, ti, 'way-back');
    await page.keyboard.press('ArrowDown');
    await back.click();
    await api.waitState((s) => at(s) === 'Велик е Бог/2' && !s.return_to, 'back in the song');
    await expect(back).toHaveCount(0);

    // With the key, from another passage.
    await api.post('/api/live', { item: aside, slide_index: 0 });
    await expect(back).toHaveCount(1);
    await page.keyboard.press('KeyR');
    await api.waitState((s) => at(s) === 'Велик е Бог/2', 'back with the key');
    await page.keyboard.press('KeyR');

    await expect(page.locator('.mask-note')).toHaveCount(0);
    await page.keyboard.press('.');
    await expect(page.locator('.mask-note')).toHaveText(t('black_on'));
    expect(await clippedIn(page, '.show-side')).toEqual([]);
    await evidence(page, ti, 'black');
  });

  test('slides that change by themselves: one button, and the seconds while they do', async ({ page, api, lang, t }, ti) => {
    await api.addSongs('Amazing Grace');
    await api.goLive(0);
    await openConsole(page, lang);
    const button = page.locator('.show-side .loop-btn');
    const seconds = page.locator('.show-side .loop-sel');
    await expect(button).toHaveAttribute('aria-pressed', 'false');
    await expect(seconds).toHaveCount(0);
    await button.click();
    await api.waitState((s) => s.auto_loop.enabled, 'the loop');
    await expect(button).toHaveAttribute('aria-pressed', 'true');
    await seconds.selectOption('10');
    await api.waitState((s) => s.auto_loop.enabled && s.auto_loop.interval_secs === 10, 'every 10 seconds');
    expect(await clippedIn(page, '.show-side')).toEqual([]);
    await evidence(page, ti, 'loop');
    await button.click();
    await api.waitState((s) => !s.auto_loop.enabled, 'no loop');
    await expect(seconds).toHaveCount(0);
  });
});

test('Classic has the way back too', async ({ page, api, lang, t }, ti) => {
  await api.addSongs('Велик е Бог');
  await api.goLive(0, 1);
  await openConsole(page, lang);
  await api.post('/api/live', { item: aside, slide_index: 0 });
  await expect(page.locator('.live-panel .return-btn')).toContainText(t('return_to').replace('{title}', 'Велик е Бог'));
  expect(await clippedIn(page, '.live-panel')).toEqual([]);
  await evidence(page, ti, 'way-back-classic');
  await page.locator('.return-btn').click();
  await api.waitState((s) => at(s) === 'Велик е Бог/1', 'back');
});
