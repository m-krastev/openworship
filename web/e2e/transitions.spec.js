// The transition between slides on the projector: its kind and time, from Settings.
import { newItem } from '../src/lib/layoutItems.js';
import { test, expect, openConsole, clippedIn, evidence } from './helpers.js';
import { DIRECTIONS, TRANSITIONS } from '../src/lib/slideTransition.js';

/** Stops what is moving in the middle of its time, and says where the slides are. */
const halfway = (projector, at = 0.2) =>
  projector.evaluate(async (at) => {
    // (Svelte starts each with an empty one, without a duration.)
    const moving = () => document.getAnimations().filter((a) => a.effect.target?.matches('.main-box') && a.effect.getTiming().duration);
    while (moving().length < 2) await new Promise(requestAnimationFrame);
    for (const a of document.getAnimations()) {
      a.pause();
      a.currentTime = a.effect.getTiming().duration * at;
    }
    return [...document.querySelectorAll('.main-box')].map((el) => {
      const s = getComputedStyle(el);
      const m = new DOMMatrixReadOnly(s.transform);
      return { text: el.textContent.trim().slice(0, 13), x: Math.round(m.m41), y: Math.round(m.m42), opacity: Number(s.opacity) };
    });
  }, at);
const goOn = (projector) => projector.evaluate(() => document.getAnimations().forEach((a) => a.finish()));

test('every kind moves the old slide out and the new one in, and back the other way', async ({ context, api }, info) => {
  await api.addSongs('Amazing Grace', 'Велик е Бог');
  await api.patchSettings({ slide_transitions: true, transition_ms: 1000 });
  await api.goLive(0);
  const projector = await context.newPage();
  await projector.setViewportSize({ width: 960, height: 540 });
  await projector.goto('/display');
  await expect(projector.locator('.main-box')).toHaveCount(1);
  await expect(projector.locator('.main-box')).toContainText('Amazing grace');
  const box = projector.locator('.main-box');
  const inPlace = async (words, what) => {
    await goOn(projector);
    await expect(box, what).toHaveCount(1);
    await expect(box, what).toContainText(words);
    expect(await box.evaluate((el) => [getComputedStyle(el).transform, getComputedStyle(el).clipPath, getComputedStyle(el).opacity].join()), what).toBe('none,none,1');
  };
  for (const [kind, goes] of Object.entries(TRANSITIONS)) {
    // Every direction of the slide; one of the others (lib/slideTransition.test.js has them all).
    for (const direction of kind === 'slide' ? Object.keys(DIRECTIONS) : goes ? ['left'] : ['down']) {
      const what = `${kind} ${direction}`;
      await api.patchSettings({ transition: kind, transition_direction: direction });
      await expect.poll(() => projector.evaluate(() => document.getAnimations().length)).toBe(0);
      await api.post('/api/live/next');
      const [was, now] = await halfway(projector, kind === 'fade_out_in' ? 0.12 : 0.2);
      expect([was.text, now.text], what).toEqual(['Amazing grace', 'I once was lo']);
      if (kind === 'fade') expect(was.opacity + now.opacity, what).toBeCloseTo(1, 1);
      if (kind === 'slide') {
        const [x, y] = DIRECTIONS[direction];
        expect([Math.sign(was.x), Math.sign(was.y)], what).toEqual([x, y]);
        // Side by side, a screen apart.
        expect([Math.abs(now.x - was.x), Math.abs(now.y - was.y)], what).toEqual([x ? 1920 : 0, y ? 1080 : 0]);
      }
      await evidence(projector, info, `transition-${kind}-${direction}`);
      await inPlace('I once was lost', what);
      await api.post('/api/live/prev');
      const back = await halfway(projector);
      expect([back[0].text, back[1].text], what).toEqual(['I once was lo', 'Amazing grace']);
      if (kind === 'slide') expect(Math.sign(back[0].x || back[0].y), `${what}, back`).toBe(-Math.sign(was.x || was.y));
      await inPlace('Amazing grace', what);
    }
  }
});

test('quick presses: one slide is left, in its place; none and low power: at once', async ({ context, api }) => {
  await api.addSongs('Велик е Бог');
  await api.patchSettings({ slide_transitions: true, transition: 'slide', transition_ms: 400 });
  await api.goLive(0);
  const projector = await context.newPage();
  await projector.goto('/display');
  const box = projector.locator('.main-box');
  await expect(box).toContainText('Велик е Бог');
  for (let i = 0; i < 4; i++) await api.post('/api/live/next');
  await expect(box).toHaveCount(1);
  await expect(box).toContainText('Свят, свят, свят');
  await expect.poll(() => box.evaluate((el) => getComputedStyle(el).transform)).toBe('none');
  for (const off of [{ slide_transitions: false }, { slide_transitions: true, low_power: true }]) {
    await api.patchSettings({ ...off, transition_ms: 3000 });
    await expect.poll(() => projector.evaluate(() => document.getAnimations().length)).toBe(0);
    await api.post('/api/live/prev');
    await expect(box).toContainText('Пея аз', { timeout: 1000 });
    await expect(box).toHaveCount(1, { timeout: 1000 });
    expect(await projector.evaluate(() => document.getAnimations().length)).toBe(0);
    await api.post('/api/live/next');
    await expect(box).toContainText('Свят, свят, свят', { timeout: 1000 });
  }
});

test('nothing of the last song comes back from under Black, nor when going back and forth', async ({ context, api }) => {
  await api.addSongs('Amazing Grace', 'Велик е Бог');
  await api.patchSettings({ slide_transitions: true, transition: 'slide', transition_ms: 3000, unblank_on_live: false });
  await api.goLive(0);
  const projector = await context.newPage();
  await projector.goto('/display');
  const box = projector.locator('.main-box');
  await expect(box).toContainText('Amazing grace');
  await api.mask('black');
  await expect(projector.locator('.black-mask.active')).toHaveCount(1);
  await api.goLive(1);
  await expect(box).toHaveCount(1, { timeout: 1000 });
  await expect(box).toContainText('Велик е Бог');
  await api.mask('normal');
  await expect(box).toHaveCount(1, { timeout: 1000 });

  // Back while it still leaves: it comes in anew, over the other one, and leaves the right way.
  await api.post('/api/live/next');
  await expect(box).toHaveCount(2);
  await api.post('/api/live/prev');
  await expect.poll(() => box.evaluateAll((all) => all.at(-1).textContent.includes('Велик е Бог'))).toBe(true);
  await goOn(projector);
  await expect(box).toHaveCount(1);
  await api.patchSettings({ slide_transitions: false });
  await expect.poll(() => projector.evaluate(() => document.getAnimations().length)).toBe(0);
  await api.post('/api/live/next');
  await expect(box).toHaveCount(1, { timeout: 1000 });
});

// A transparent output has nothing to put over the words: they fade away, and others that come
// meanwhile come alone, with their own footer.
for (const cover of ['black', 'clear_text']) {
  test(`hidden in the middle of a transition on a transparent output (${cover})`, async ({ context, api }) => {
    for (const title of ['Amazing Grace', 'Велик е Бог', 'Песен 01']) {
      const song = await api.songByTitle(title);
      await api.post('/api/service/add', { ...song, slides: song.slides.map((sl) => ({ ...sl, footer: `© ${title}` })) });
    }
    await api.patchSettings({ slide_transitions: true, transition: 'slide', transition_ms: 3000, unblank_on_live: false });
    await api.goLive(0);
    await api.put('/api/outputs/clear', { id: 'clear', name: 'Clear', background: 'transparent' });
    const projector = await context.newPage();
    await projector.goto('/display/clear');
    const box = projector.locator('.main-box');
    const seen = (what, n) => projector.locator(what).evaluateAll((all, n) => all.filter((el) => getComputedStyle(el).visibility === 'visible').map((el) => el.textContent.trim().slice(0, n)), n);
    await expect(box).toContainText('Amazing grace');
    await api.goLive(1);
    await expect(box).toHaveCount(2);
    await api.mask(cover);
    await projector.waitForTimeout(150);
    await api.goLive(2);
    await api.mask('normal');
    await expect(box.last()).toContainText('Песен 1');
    expect(await seen('.main-box', 7)).toEqual(['Песен 1']);
    expect(await seen('.footer-box', 20)).toEqual(['© Песен 01']);
    // From song to song there are never more than two footers either.
    await api.goLive(0);
    await api.goLive(1);
    await api.goLive(2);
    await expect.poll(async () => (await seen('.footer-box', 20)).length).toBeLessThanOrEqual(2);
    await goOn(projector);
    await expect(box).toHaveCount(1);
    await api.del('/api/outputs/clear');
  });
}

test('hidden words take their footer and their items with them', async ({ context, api }) => {
  const ref = { song_id: (await api.songByTitle('Amazing Grace')).source_id, key: 'v1' };
  const other = { song_id: (await api.songByTitle('Песен 01')).source_id, key: 'v1' };
  const put = (ref, text) => api.put('/api/slide-items', { ...ref, items: text ? [{ ...newItem('text', text), id: 'x' }] : [] });
  await put(ref, 'Добре дошли');
  await put(other, 'Довиждане');
  for (const [title, footer] of [['Amazing Grace', '© A'], ['Велик е Бог', ''], ['Песен 01', '']]) {
    const song = await api.songByTitle(title);
    await api.post('/api/service/add', { ...song, slides: song.slides.map((sl) => ({ ...sl, footer })) });
  }
  await api.patchSettings({ slide_transitions: true, transition: 'fade', transition_ms: 3000, unblank_on_live: false });
  await api.goLive(0);
  const projector = await context.newPage();
  await projector.goto('/display');
  const seen = (what) => projector.locator(what).evaluateAll((all) => all.filter((el) => getComputedStyle(el).visibility === 'visible').map((el) => el.textContent.trim()));
  await expect(projector.locator('.slide-items')).toHaveText('Добре дошли');
  await api.mask('clear_text');
  await projector.waitForTimeout(150);
  await api.goLive(1);
  await api.mask('normal');
  await expect(projector.locator('.main-box').last()).toContainText('Велик е Бог');
  expect([await seen('.footer-box'), await seen('.slide-items')]).toEqual([[], []]);
  // From one song to another they give way like the footer.
  await goOn(projector);
  await api.goLive(0);
  await expect(projector.locator('.slide-items').last()).toHaveText('Добре дошли');
  await goOn(projector);
  await expect(projector.locator('.slide-items')).toHaveCount(1);
  await api.goLive(2);
  await expect(projector.locator('.slide-items')).toHaveText(['Добре дошли', 'Довиждане']);
  await goOn(projector);
  await expect(projector.locator('.slide-items')).toHaveCount(1);
  await expect(projector.locator('.slide-items')).toHaveText('Довиждане');
  await put(ref, '');
  await put(other, '');
});

// On an output with a colour of its own the words go under Black, and the colour stays.
for (const output of ['/display', '/display/green']) {
  test(`Black in the middle of a transition ends it (${output})`, async ({ context, api }) => {
    await api.addSongs('Amazing Grace', 'Велик е Бог', 'Песен 01');
    await api.patchSettings({ slide_transitions: true, transition: 'fade', transition_ms: 3000, unblank_on_live: false });
    await api.goLive(0);
    await api.put('/api/outputs/green', { id: 'green', name: 'Green', background: 'color', background_color: '#008000' });
    const projector = await context.newPage();
    await projector.goto(output);
    const box = projector.locator('.main-box');
    const seen = () => box.evaluateAll((all) => all.filter((el) => getComputedStyle(el).visibility === 'visible' && Number(getComputedStyle(el).opacity) > 0).map((el) => el.textContent.trim().slice(0, 7)));
    await expect(box).toContainText('Amazing grace');
    for (const wait of [0, 400]) {
      await expect(box).toHaveCount(1);
      const first = (await seen())[0];
      await api.goLive(1);
      await expect(box).toHaveCount(2);
      await api.mask('black');
      await expect(projector.locator('.black-mask.active')).toHaveCount(1);
      await projector.waitForTimeout(wait);
      await api.goLive(2);
      if (output === '/display') await expect(box.last()).toContainText('Песен 1');
      else await projector.waitForTimeout(100);
      await api.mask('normal');
      await expect(projector.locator('.black-mask.active')).toHaveCount(0);
      expect(await seen(), `after ${wait} ms`).not.toContain(first);
      await expect(box.last()).toContainText('Песен 1');
      await goOn(projector);
      await expect(box).toHaveCount(1);
      await api.goLive(0);
      await expect(box.last()).toContainText('Amazing grace');
      await goOn(projector);
      await expect(box).toHaveCount(1);
    }
    await api.del('/api/outputs/green');
  });
}

test('chosen in Settings: the kind, a speed, or a time of its own', async ({ page, api, lang, t }, info) => {
  await openConsole(page, lang);
  await page.keyboard.press('Control+Comma');
  const saved = async () => {
    const s = await api.settings();
    return [s.slide_transitions, s.transition, s.transition_direction, s.transition_ms].join();
  };
  const kind = page.getByRole('combobox', { name: t('settings_transition'), exact: true });
  await expect(kind).toHaveValue('fade');
  await kind.selectOption({ label: t('transition_slide') });
  await expect.poll(saved).toBe('true,slide,left,200');
  await page.getByRole('group', { name: t('settings_transition_direction') }).getByRole('button', { name: t('transition_up'), exact: true }).click();
  await expect.poll(saved).toBe('true,slide,up,200');
  const speeds = page.getByRole('group', { name: t('settings_transition_time') });
  await speeds.getByRole('button', { name: t('transition_slow'), exact: true }).click();
  await expect.poll(saved).toBe('true,slide,up,1000');
  const ms = page.getByRole('spinbutton', { name: t('settings_transition_ms') });
  await expect(ms).toHaveValue('1000');
  await ms.fill('350');
  await ms.press('Enter');
  await expect.poll(saved).toBe('true,slide,up,350');
  await expect(speeds.locator('[aria-pressed="true"]')).toHaveCount(0);
  expect(await clippedIn(page, '.dlg-window')).toEqual([]);
  await kind.scrollIntoViewIfNeeded();
  await evidence(page, info, 'transition-settings');
  await ms.fill('9');
  await ms.press('Tab');
  await expect(ms).toHaveValue('50');
  await kind.selectOption('none');
  await expect.poll(saved).toBe('false,slide,up,50');
  await expect(speeds).toHaveCount(0);
  // The sample plays it.
  await kind.selectOption({ label: t('transition_fade') });
  await ms.fill('1000');
  await ms.press('Tab');
  const sample = page.getByRole('button', { name: t('settings_transition_sample') });
  await expect(sample.locator('.words')).toHaveCount(1);
  await sample.click();
  await expect(sample.locator('.words')).toHaveCount(2);
  await expect(sample.locator('.words')).toHaveCount(1);
});
