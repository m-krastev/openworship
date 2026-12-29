// Words changed for this service only (src/own_words.rs), from the menus of a slide and of a service
// item; and the cards in the grid, which are the slide as the projector shows it, only smaller.
import { test, expect, openConsole, clippedIn, evidence, pickFile } from './helpers.js';

test.beforeEach(({}, ti) => test.skip(!ti.project.name.endsWith('1280'), 'behaviour: once per language'));

const live = (s) => s.layers.slide.item;
const words = (item) => item.slides.map((s) => s.text);
const dialog = (page) => page.locator('.words-dialog');

for (const layout of ['show', 'classic']) {
  test.describe(layout, () => {
    test.use({ layout });

    test('a line on the screen is put right, for this service only', async ({ page, api, lang, t }, ti) => {
      await api.addSongs('Велик е Бог');
      await api.goLive(0, 1);
      const before = await api.state();
      const song = before.service[0];
      await openConsole(page, lang);
      const card = page.locator(layout === 'show' ? '.show-block.live-block .sg-card' : '.live-panel .slide-card, .live-panel .sg-card').nth(1);
      await card.click({ button: 'right' });
      await page.getByRole('menuitem', { name: `${t('words_edit_slide')}…` }).click();
      const field = dialog(page).getByRole('textbox');
      await expect(field).toHaveValue(song.slides[1].raw_text);
      // It says that the hall will see it, and only then.
      const save = (key) => dialog(page).getByRole('button', { name: t(key), exact: true });
      await expect(save('save_show')).toBeVisible();
      await api.mask('black');
      await expect(save('save')).toBeVisible();
      await api.mask('normal');
      await expect(save('save_show')).toBeVisible();
      await expect(dialog(page)).not.toContainText(t('words_hint'));
      await dialog(page).getByRole('button', { name: t('info') }).click();
      await expect(dialog(page)).toContainText(t('words_hint'));
      await page.keyboard.press('Escape'); // closes the explanation, not the window
      await expect(dialog(page)).not.toContainText(t('words_hint'));
      await field.fill('Поправен ред\nза днес');
      expect(await clippedIn(page, '.words-dialog')).toEqual([]);
      await evidence(page, ti, `words-slide-${layout}`);
      await field.press('Control+Enter');
      const after = await api.waitState((s) => words(live(s))[1] === 'Поправен ред\nза днес', 'on the screen');
      await expect(dialog(page)).toHaveCount(0);
      expect(after.layers.slide.slide_index).toBe(1);
      expect(words(after.service[0])).toEqual(words(live(after)));
      // The library has its own words still, also for the next one from it.
      expect(words(await api.song(song.source_id))).toEqual(words(song));
      await expect(page.locator('.service-panel, .show-service').locator('.media-mark').first()).toHaveAttribute('title', t('words_own'));
    });
  });
}

test('a song in the service: its slides are changed, moved, repeated and left out, and saved with it', async ({ page, api, lang, t }, ti) => {
  page.on('dialog', (d) => d.accept());
  await api.addSongs('Велик е Бог');
  const song = (await api.state()).service[0];
  await openConsole(page, lang);
  const row = page.locator('.service-panel .service-item-row').first();
  const open = async (name) => {
    await row.click({ button: 'right' });
    await page.getByRole('menuitem', { name }).click();
  };
  await row.click({ button: 'right' });
  await expect(page.getByRole('menuitem', { name: t('edit_song') })).toHaveCount(0);
  await expect(page.getByRole('menuitem', { name: t('words_library') })).toHaveCount(0);
  await page.keyboard.press('Escape');
  await open(`${t('words_edit')}…`);
  const fields = dialog(page).getByRole('textbox');
  await expect(fields).toHaveCount(song.slides.length);
  await fields.first().fill('Само днес');
  await dialog(page).getByTitle(t('words_copy')).first().click();
  await fields.nth(1).fill('И още нещо');
  await dialog(page).getByTitle(t('move_down')).first().click();
  await dialog(page).getByTitle(t('words_leave_out')).last().click();
  expect(await clippedIn(page, '.words-dialog')).toEqual([]);
  await evidence(page, ti, 'words-song');
  await dialog(page).getByRole('button', { name: t('save'), exact: true }).click();
  const now = await api.waitState((s) => s.service[0].own_words, 'its own words');
  expect(words(now.service[0]).slice(0, 2)).toEqual(['И още нещо', 'Само днес']);
  expect(now.service[0].slides).toHaveLength(song.slides.length);
  await evidence(page, ti, 'words-mark');

  // In the service file too.
  await expect(dialog(page)).toHaveCount(0); // it takes the keys while it is open
  const [download] = await Promise.all([page.waitForEvent('download'), page.keyboard.press('Control+S')]);
  const file = ti.outputPath('service.osz');
  await download.saveAs(file);
  await api.post('/api/service/clear');
  pickFile(file);
  await page.keyboard.press('Control+O');
  const back = await api.waitState((s) => s.service.length === 1, 'the file');
  expect([words(back.service[0]), back.service[0].own_words, back.service[0].source_id]).toEqual([words(now.service[0]), true, song.source_id]);

  await open(t('words_library'));
  const again = await api.waitState((s) => !s.service[0].own_words, 'the words of the library');
  expect(words(again.service[0])).toEqual(words(song));
});

test('two consoles with the same song: the second one is told, and loses nothing it typed', async ({ page, api, lang, t }, ti) => {
  await api.addSongs('Велик е Бог');
  const song = (await api.state()).service[0];
  await openConsole(page, lang);
  await page.locator('.service-panel .service-item-row').first().click({ button: 'right' });
  await page.getByRole('menuitem', { name: `${t('words_edit')}…` }).click();
  await dialog(page).getByRole('textbox').nth(1).fill('Другата поправка');
  const had = song.slides.map((s) => s.raw_text);
  await api.post('/api/words', { id: song.id, had, slides: had.map((text, from) => ({ from, text: from ? text : 'Първата поправка' })) });
  await dialog(page).getByRole('button', { name: t('save'), exact: true }).click();
  await expect(dialog(page).getByRole('alert')).toHaveText(t('words_changed'));
  await expect(dialog(page).getByRole('textbox').nth(1)).toHaveValue('Другата поправка');
  const now = words((await api.state()).service[0]);
  expect(now.slice(0, 2)).toEqual(['Първата поправка', song.slides[1].text]);
  expect(await clippedIn(page, '.words-dialog')).toEqual([]);
  await evidence(page, ti, 'words-changed');

  // Saved anyway: both corrections are there. (Ctrl+S is the window's, not the service's.)
  await page.keyboard.press('Control+S');
  await expect(dialog(page)).toHaveCount(0);
  expect(words((await api.state()).service[0]).slice(0, 2)).toEqual(['Първата поправка', 'Другата поправка']);

  // Or the new words instead of what was typed.
  await page.locator('.service-panel .service-item-row').first().click({ button: 'right' });
  await page.getByRole('menuitem', { name: `${t('words_edit')}…` }).click();
  await dialog(page).getByRole('textbox').first().fill('Не така');
  const other = (await api.state()).service[0].slides.map((s) => s.raw_text);
  await api.post('/api/words', { id: song.id, had: other, slides: other.map((text, from) => ({ from, text: from ? text : 'Трета поправка' })) });
  await dialog(page).getByRole('button', { name: t('save'), exact: true }).click();
  await dialog(page).getByRole('button', { name: t('words_reload') }).click();
  await expect(dialog(page).getByRole('alert')).toHaveCount(0);
  await expect(dialog(page).getByRole('textbox').first()).toHaveValue('Трета поправка');

  // Gone from the service: it says so.
  await dialog(page).getByRole('textbox').first().fill('Късно');
  await api.post(`/api/service/remove/id:${encodeURIComponent(song.id)}`);
  await dialog(page).getByRole('button', { name: t('save'), exact: true }).click();
  await expect(dialog(page).getByRole('alert')).toHaveText(t('words_gone'));
  await expect(dialog(page).getByRole('textbox').first()).toHaveValue('Късно');
});

test('a slide that somebody removed meanwhile does not overwrite another verse', async ({ page, api, lang, t }) => {
  await api.addSongs('Велик е Бог');
  const song = (await api.state()).service[0];
  const had = song.slides.map((s) => s.raw_text);
  await openConsole(page, lang);
  await page.locator('.service-panel .service-item-row').first().click({ button: 'right' });
  await page.getByRole('menuitem', { name: `${t('words_edit')}…` }).click();
  const fields = dialog(page).getByRole('textbox');
  await fields.first().fill('Моята поправка');
  await api.post('/api/words', { id: song.id, had, slides: had.map((text, from) => ({ from, text })).filter((s) => s.text !== had[0]) });
  const now = words((await api.state()).service[0]);
  await page.keyboard.press('Control+S');
  await expect(dialog(page).getByRole('alert')).toHaveText(t('words_changed'));
  await page.keyboard.press('Control+S');
  await expect(dialog(page).getByRole('alert')).toHaveText(t('words_slide_gone'));
  await expect(fields.first()).toHaveValue('Моята поправка');
  expect(words((await api.state()).service[0])).toEqual(now);
});

test('nothing can be typed that would be lost while the words are being saved', async ({ page, api, lang, t }) => {
  await api.addSongs('Велик е Бог');
  await openConsole(page, lang);
  await page.locator('.service-panel .service-item-row').first().click({ button: 'right' });
  await page.getByRole('menuitem', { name: `${t('words_edit')}…` }).click();
  let go;
  const wait = new Promise((r) => (go = r));
  await page.route('**/api/words', (route) => wait.then(() => route.continue()));
  const field = dialog(page).getByRole('textbox').first();
  await field.fill('Готово');
  await field.press('Control+S');
  await page.keyboard.type(' и още');
  await expect(field).toHaveValue('Готово');
  go();
  await expect(dialog(page)).toHaveCount(0);
  expect(words((await api.state()).service[0])[0]).toBe('Готово');
});

test('the automatic slides are a submenu of the service item, whole on screen', async ({ page, api, lang, t }, ti) => {
  await api.addSongs('Велик е Бог');
  await openConsole(page, lang);
  const row = page.locator('.service-panel .service-item-row').first();
  const choose = async (key) => {
    await row.click({ button: 'right' });
    await page.getByRole('menuitem', { name: t('auto_play') }).hover();
    const menu = page.locator('.submenu');
    const box = await menu.boundingBox();
    expect(box.x).toBeGreaterThanOrEqual(0);
    expect(box.x + box.width).toBeLessThanOrEqual(page.viewportSize().width);
    await evidence(page, ti, `auto-play-${key}`);
    await menu.getByRole('menuitemcheckbox', { name: t(key) }).click();
  };
  await choose('auto_play_loop');
  await api.waitState((s) => s.service[0].auto_play?.mode === 'loop', 'loops');
  await choose('auto_play_once');
  await api.waitState((s) => s.service[0].auto_play?.mode === 'once', 'once');
});

/** The words of an element, line by line as the browser broke them. */
const linesOf = (locator) =>
  locator.evaluate((el) => {
    const lines = [];
    const walk = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    let top = null;
    for (let n = walk.nextNode(); n; n = walk.nextNode()) {
      for (const m of n.data.matchAll(/\S+/g)) {
        const r = document.createRange();
        r.setStart(n, m.index);
        r.setEnd(n, m.index + m[0].length);
        const box = r.getBoundingClientRect();
        if (top === null || Math.abs(box.top - top) > box.height / 2) lines.push([]);
        top = box.top;
        lines.at(-1).push(m[0]);
      }
    }
    return lines.map((l) => l.join(' '));
  });

test.describe('cards', () => {
  test.use({ layout: 'show' });

  test('break their lines where the projector does, in every size', async ({ page, api, lang, t, context }, ti) => {
    const long = 'ЦАРЯТ НА ВЕЧНОСТТА – ЦАРЯТ НА ЦЕЛИЯ СВЯТ ДОЙДЕ ДА НИ СПАСИ И ДА НИ ДАДЕ СВОЯ МИР ЗАВИНАГИ\nАЛИЛУЯ';
    const slide = { id: 'x1', tag: '1', openlp_key: null, section_type: 'other', text: long, raw_text: long, footer: null, verse_ref: null, bible_meta: null };
    await api.post('/api/service/add', { id: 'long', kind: 'custom', title: 'Дълъг', notes: '', slides: [slide] });
    await api.goLive(0);
    const screen = await context.newPage();
    await screen.setViewportSize({ width: 1920, height: 1080 });
    await screen.goto('/display');
    const there = screen.locator('.main-text').first();
    await expect(there).toContainText('ВЕЧНОСТТА');
    const wanted = await linesOf(there);
    expect(wanted.length).toBeGreaterThan(2);
    await openConsole(page, lang);
    const card = page.locator('.show-block .sg-card').first();
    const button = page.locator('.card-size').first();
    const widths = [];
    for (let i = 0; i < 3; i++) {
      expect(await linesOf(card.locator('.sg-lines'))).toEqual(wanted);
      widths.push(Math.round((await card.boundingBox()).width));
      await evidence(page, ti, `cards-${i}`);
      await button.click();
    }
    expect(new Set(widths).size, 'three sizes').toBe(3);
    await expect(button).toHaveAttribute('title', new RegExp(`^(${['s', 'm', 'l'].map((x) => t(`slides_size_${x}`)).join('|')})$`));
  });
});
