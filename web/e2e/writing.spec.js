// The song editor's Text view, the formatting buttons, printing slides, cards with large text.
import { execFileSync, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import { newItem } from '../src/lib/layoutItems.js';
import { test, expect, openConsole, clippedIn, evidence } from './helpers.js';

/** Poppler's; without it the words in a PDF aren't looked at. */
const PDFTOTEXT = !spawnSync('pdftotext', ['-v']).error;

const textarea = (page) => page.locator('.ed-window .text-view textarea');
const only1280 = (ti) => test.skip(!ti.project.name.endsWith('1280'), 'one size is enough');

async function newSong(page, t, title) {
  await page.locator('.library-panel .lib-toolbar .icon-btn').first().click();
  const ed = page.locator('.ed-window');
  await ed.locator('.field input').first().fill(title);
  return ed;
}
const select = (el, from, to) => el.evaluate((n, [a, b]) => (n.focus(), n.setSelectionRange(a, b)), [from, to]);

test('a song as one text: headings in the console’s language, nothing changed by looking', async ({ page, api, lang, t }, ti) => {
  await openConsole(page, lang);
  const song = await api.songByTitle('Amazing Grace');
  await page.locator('.library-panel .compact-row', { hasText: 'Amazing Grace' }).first().click({ button: 'right' });
  await page.getByRole('menuitem', { name: t('edit_song') }).click();
  const ed = page.locator('.ed-window');
  await expect(ed.locator('.verse-box').first()).toBeVisible();
  const first = await ed.locator('.verse-box textarea').first().inputValue();
  await ed.getByRole('button', { name: t('ed_view_text'), exact: true }).click();
  await expect(textarea(page)).toHaveValue(new RegExp(`^\\[${t('verse_type_v')} 1\\]\\n`));
  expect(await textarea(page).inputValue()).not.toContain('---[');
  expect(await clippedIn(page, '.ed-window')).toEqual([]);
  await evidence(page, ti, 'song-editor-text');
  await ed.getByRole('button', { name: t('ed_view_verses'), exact: true }).click();
  await expect(ed.locator('.verse-box textarea').first()).toHaveValue(first);
  // Nothing to save: it closes without a question.
  await page.keyboard.press('Escape');
  await expect(ed).toBeHidden();
  expect((await api.song(song.source_id)).slides.map((s) => s.raw_text)).toEqual(song.slides.map((s) => s.raw_text));
});

test('a pasted song: verses, the chorus and the order; saved as OpenLP has it', async ({ page, api, lang, t }, ti) => {
  only1280(ti);
  await openConsole(page, lang);
  const title = `Поставена ${ti.project.name}`;
  const ed = await newSong(page, t, title);
  await ed.getByRole('button', { name: t('ed_view_text'), exact: true }).click();
  await textarea(page).fill('Куплет 1:\n[G]Първи ред\n[Am7/C]\nвтори ред\n\nПрипев:\nСлава {st}Тебе{/st}\n\n2.\nТрети ред\n[--}{--]\nчетвърти\n\nПрипев:\n');
  await expect(ed.locator('.part')).toHaveText(['V1', 'C1', 'V2', 'C1']);
  await ed.locator('.part').nth(2).click();
  expect(await textarea(page).evaluate((n) => n.value.slice(n.selectionStart, n.selectionStart + 2))).toBe('2.');
  // Two slides of the first verse, by the button.
  const all = await textarea(page).inputValue();
  await select(textarea(page), all.indexOf('[Am7'), all.indexOf('[Am7'));
  await ed.getByRole('button', { name: t('fmt_split') }).click();
  await expect(textarea(page)).toHaveValue(/Първи ред\n\[--\}\{--\]\n\[Am7/);
  // The next heading by its button, under the last.
  await textarea(page).evaluate((n) => n.setSelectionRange(n.value.length, n.value.length));
  await ed.locator('.add-row .btn-sm').nth(2).click();
  await page.keyboard.type('мост');
  await expect(ed.locator('.part')).toHaveText(['V1', 'C1', 'V2', 'C1', 'B1']);
  await evidence(page, ti, 'song-editor-paste');
  await ed.getByRole('button', { name: t('ed_view_verses'), exact: true }).click();
  await expect(ed.locator('.verse-box')).toHaveCount(4);
  await ed.locator('.btn-sm.primary').click();
  await expect(ed).toBeHidden();
  const song = await api.songByTitle(title);
  expect(song.slides.map((s) => s.tag)).toEqual(['V1', 'V1', 'C1', 'V2', 'V2', 'C1', 'B1']);
  expect(song.slides[1].raw_text).toContain('[Am7/C]');
  await api.del(`/api/songs/${song.source_id}`);
});

test('a new part is not lost: the order on the screen is written out, with what it leaves out', async ({ page, api, lang, t }, ti) => {
  only1280(ti);
  const title = `Ред ${ti.project.name}`;
  const { id } = await api.post('/api/songs', { title, verse_order: 'v1 c1 v2 c1', authors: ['x'], verses: ['v1', 'c1', 'v2'].map((k) => ({ verse_type: k[0], label: k[1], raw_text: `думи ${k}\nи още` })) });
  await openConsole(page, lang);
  await page.locator('.library-panel .compact-row', { hasText: title }).first().click({ button: 'right' });
  await page.getByRole('menuitem', { name: t('edit_song') }).click();
  const ed = page.locator('.ed-window');
  await ed.getByRole('button', { name: t('ed_view_text'), exact: true }).click();
  const order = ed.locator('.ed-order');
  await expect(order.locator('.ow-chip')).toHaveText(['V1', 'C1', 'V2', 'C1']);
  // Twice the same button: two verses, not one number twice.
  await textarea(page).evaluate((n) => (n.focus(), n.setSelectionRange(n.value.length, n.value.length)));
  await ed.locator('.add-row .btn-sm').first().click();
  await ed.locator('.add-row .btn-sm').first().click();
  await expect(ed.locator('.part')).toHaveText(['V1', 'C1', 'V2', 'V3', 'V4']);
  await page.keyboard.type('нови думи');
  await expect(order).toContainText(`${t('ed_order_left')}: V4`);
  expect(await clippedIn(page, '.ed-window')).toEqual([]);
  await evidence(page, ti, 'song-editor-order');
  // Not saved like that without a question.
  await page.keyboard.press('Control+s');
  await expect(page.getByRole('alertdialog')).toContainText('V4');
  await page.getByRole('button', { name: t('ask_keep_editing') }).click();
  await ed.locator('.ed-order-add').click();
  await expect(order.locator('.ow-chip')).toHaveText(['V1', 'C1', 'V2', 'C1', 'V4']);
  await page.keyboard.press('Control+s');
  await expect(ed).toBeHidden();
  expect((await api.song(id)).slides.map((s) => s.tag)).toEqual(['V1', 'C1', 'V2', 'C1', 'V4']);
  await api.del(`/api/songs/${id}`);
});

test('bold over two stanzas and over a split: each has its own', async ({ page, lang, t }, ti) => {
  only1280(ti);
  await openConsole(page, lang);
  const ed = await newSong(page, t, 'x');
  await ed.getByRole('button', { name: t('ed_view_text'), exact: true }).click();
  const el = textarea(page);
  await el.fill('а б\nв г\n\nд е\nж з');
  await select(el, 0, 100);
  await page.keyboard.press('Control+b');
  await expect(el).toHaveValue('{st}а б\nв г{/st}\n\n{st}д е\nж з{/st}');
  const at = (await el.inputValue()).indexOf('в г');
  await select(el, at, at);
  await ed.getByRole('button', { name: t('fmt_split') }).click();
  await expect(el).toHaveValue('{st}а б{/st}\n[--}{--]\n{st}в г{/st}\n\n{st}д е\nж з{/st}');
  await expect(ed.locator('.part')).toHaveText(['V1', 'V2']);
});

test('formatting: buttons and Ctrl+B/I/U on the selected words, taken back with Ctrl+Z', async ({ page, api, lang, t }, ti) => {
  only1280(ti);
  await api.addSongs('Amazing Grace');
  await openConsole(page, lang);
  const ed = await newSong(page, t, 'x');
  const el = ed.locator('.verse-box textarea').first();
  await el.fill('[G]Велик е Бог');
  await select(el, 3, 8);
  await ed.getByRole('button', { name: t('fmt_bold') }).click();
  await expect(el).toHaveValue('[G]{st}Велик{/st} е Бог');
  await expect(el).toBeFocused();
  expect(await el.evaluate((n) => n.value.slice(n.selectionStart, n.selectionEnd))).toBe('{st}Велик{/st}');
  await page.keyboard.press('Control+b');
  await expect(el).toHaveValue('[G]Велик е Бог');
  await page.keyboard.press('Control+i');
  await expect(el).toHaveValue('[G]{it}Велик{/it} е Бог');
  // Ctrl+U underlines; the service's Undo doesn't hear it.
  await page.keyboard.press('Control+u');
  await expect(el).toHaveValue(/\{u\}/);
  expect((await api.state()).service).toHaveLength(1);
  await ed.getByRole('button', { name: t('fmt_color') }).click();
  await page.getByRole('menuitem', { name: t('fmt_y'), exact: true }).click();
  await expect(el).toHaveValue(/\{y\}/);
  await evidence(page, ti, 'format-bar');
  await select(el, 0, 200);
  await ed.getByRole('button', { name: t('fmt_clear') }).click();
  await expect(el).toHaveValue('[G]Велик е Бог');
  await page.keyboard.press('ControlOrMeta+z');
  await expect(el).toHaveValue(/\{y\}/);
});

test('formatting in a custom slide and in the words for one service', async ({ page, api, lang, t }, ti) => {
  only1280(ti);
  await api.addSongs('Amazing Grace');
  await openConsole(page, lang);
  await page.locator('.svc-title').first().click({ button: 'right' });
  await page.getByRole('menuitem', { name: `${t('words_edit')}…` }).click();
  const words = page.getByRole('dialog').locator('textarea').first();
  await select(words, 0, 7);
  await page.keyboard.press('Control+b');
  await expect(words).toHaveValue(/^\{st\}/);
  expect(await clippedIn(page, '[role="dialog"]')).toEqual([]);
  await evidence(page, ti, 'format-words');
});

test.describe('Show, a low library', () => {
  test.use({ layout: 'show' });
  test('the custom slide editor: Save and Cancel are always in sight, the rest scrolls', async ({ page, lang, t }, ti) => {
    only1280(ti);
    await openConsole(page, lang);
    await page.locator('.library-panel').getByTitle(t('custom_slides')).first().click();
    await page.getByRole('button', { name: t('new_custom'), exact: true }).click();
    const panel = await page.locator('.library-panel').boundingBox();
    for (const name of ['save', 'cancel']) {
      const box = await page.locator('.draft-foot').getByRole('button', { name: t(name), exact: true }).boundingBox();
      expect(box.y + box.height).toBeLessThanOrEqual(panel.y + panel.height);
    }
    expect((await page.locator('.draft textarea').boundingBox()).height).toBeGreaterThan(100);
    const theme = page.locator('.draft select');
    await theme.scrollIntoViewIfNeeded();
    const box = await theme.boundingBox();
    expect(box.y + box.height).toBeLessThanOrEqual((await page.locator('.draft-foot').boundingBox()).y + 1);
    await evidence(page, ti, 'custom-editor-show');
    // On the first, empty line already.
    const el = page.locator('.draft textarea');
    await el.focus();
    await page.keyboard.press('Control+b');
    await page.keyboard.type('дебело');
    await expect(el).toHaveValue('{st}дебело{/st}');
  });
});

/** The print dialog's paper. */
const paper = (page) => page.frameLocator('.pd-preview');
const deck = async (page, t) => {
  await page.locator('.menubar .menu-trigger').first().click();
  await page.getByRole('menuitem', { name: t('print_service') }).click();
  await page.locator('.pd-layout').getByRole('button', { name: t('print_layout_slides') }).click();
};

test('slides on paper: 1, 2 or 4 on a page, with notes', async ({ page, context, api, lang, t }, ti) => {
  only1280(ti);
  await api.addSongs('Amazing Grace', 'Велик е Бог');
  // One full of words, down to its last line.
  const lines = (n) => Array.from({ length: 9 }, (_, i) => `ред${n}${i}`).join('\n');
  await api.post('/api/service/add', { id: 'full', kind: 'custom', title: 'Обяви', subtitle: '', notes: '', slides: [1, 2, 3, 4].map((n) => ({ id: `f${n}`, tag: String(n), section_type: 'custom', text: lines(n), raw_text: lines(n) })) });
  const st = await api.state();
  const slides = st.service.flatMap((i) => i.slides);
  await openConsole(page, lang);
  await deck(page, t);
  for (const [per, w, h] of [[1, 297, 210], [2, 210, 297], [4, 297, 210]]) {
    await page.locator('.pd-row select').selectOption(String(per));
    await expect(paper(page).locator('.page')).toHaveCount(Math.ceil(slides.length / per));
    await expect(paper(page).locator('.slide')).toHaveCount(slides.length);
    const got = await paper(page).locator('html').evaluate((el) => {
      const zoom = Number(el.querySelector('.sheet').style.zoom);
      const inside = [...el.querySelectorAll('.page')].every((p) => [...p.querySelectorAll('.cell > *')].every((c) => c.getBoundingClientRect().bottom <= p.getBoundingClientRect().bottom && c.getBoundingClientRect().right <= p.getBoundingClientRect().right));
      return { css: /size: (\d+)mm (\d+)mm/.exec(el.querySelector('style').textContent).slice(1).map(Number), zoom, inside };
    });
    expect(got.css).toEqual([w, h]);
    expect(got.inside, `${per} on a page: nothing past the edge`).toBe(true);
    await evidence(page, ti, `print-slides-${per}`);
    // The PDF itself: no more pages than that, the paper as said, words as words.
    const html = await paper(page).locator('html').evaluate((el) => el.outerHTML);
    const sheet = await context.newPage();
    await sheet.goto('/api/info');
    await sheet.setContent(html, { waitUntil: 'networkidle' });
    const file = ti.outputPath(`slides-${per}.pdf`);
    const pdf = (await sheet.pdf({ path: file, preferCSSPageSize: true, printBackground: true })).toString('latin1');
    await sheet.close();
    expect(pdf.match(/\/Type \/Page\b(?!s)/g)).toHaveLength(Math.ceil(slides.length / per));
    const [, width, height] = /\/MediaBox \[0 0 ([\d.]+) ([\d.]+)\]/.exec(pdf).map(Number);
    expect(Math.abs((width / 72) * 25.4 - w) + Math.abs((height / 72) * 25.4 - h)).toBeLessThan(2);
    expect(pdf).toContain('/Font');
    // Every line of every slide is on its page.
    if (PDFTOTEXT) {
      const pages = execFileSync('pdftotext', ['-enc', 'UTF-8', file, '-'], { encoding: 'utf8' }).split('\f');
      slides.forEach((s, i) => {
        const missing = s.text.split(/\s+/).filter((word) => !pages[Math.floor(i / per)].includes(word));
        expect(missing, `slide ${i + 1}, ${per} on a page`).toEqual([]);
      });
    }
  }
  await page.getByLabel(t('print_opt_deck_notes')).check();
  await expect(paper(page).locator('.notes')).toHaveCount(slides.length);
  await evidence(page, ti, 'print-slides-notes');
  expect(await clippedIn(page, '.pd-window')).toEqual([]);
  // As words, not a picture of them.
  await expect(paper(page).locator('.slide').first()).toContainText('Amazing');
  // The choice is kept.
  await expect.poll(async () => (await api.settings()).print).toMatchObject({ layout: 'slides', per_page: 4, deck_notes: true });
});

/** The words of each page of what the print dialog would print. */
async function printed(page, context, ti, name) {
  const html = await paper(page).locator('html').evaluate((el) => el.outerHTML);
  const sheet = await context.newPage();
  await sheet.goto('/api/info');
  await sheet.setContent(html, { waitUntil: 'networkidle' });
  const file = ti.outputPath(`${name}.pdf`);
  await sheet.pdf({ path: file, preferCSSPageSize: true, printBackground: true });
  await sheet.close();
  if (process.env.OW_E2E_EVIDENCE) fs.copyFileSync(file, `${process.env.OW_E2E_EVIDENCE}/${ti.project.name}-${name}.pdf`);
  const pages = execFileSync('pdftotext', ['-enc', 'UTF-8', '-bbox', file, '-'], { encoding: 'utf8' }).split('<page ').slice(1);
  return pages.map((p) => [...p.matchAll(/yMin="([\d.]+)"[^>]*yMax="([\d.]+)">([^<]*)</g)].map(([, top, bottom, word]) => ({ word, top: Number(top), bottom: Number(bottom) })));
}

test('long notes are printed whole, on as many pages as they need', async ({ page, context, api, lang, t }, ti) => {
  only1280(ti);
  test.skip(!PDFTOTEXT, 'pdftotext is not here');
  const note = (n) => Array.from({ length: n }, (_, i) => `бел${n}x${i}`).join('\n');
  const slide = (n) => ({ id: `s${n}`, tag: String(n), section_type: 'custom', text: `слайд${n}`, raw_text: `слайд${n}` });
  for (const n of [24, 130]) await api.post('/api/service/add', { id: `n${n}`, kind: 'custom', title: `Обяви ${n}`, subtitle: '', notes: note(n), slides: [1, 2, 3].map(slide) });
  await openConsole(page, lang);
  await deck(page, t);
  await page.getByLabel(t('print_opt_deck_notes')).check();
  for (const per of [1, 2, 4]) {
    await page.locator('.pd-row select').selectOption(String(per));
    await expect(paper(page).locator('.notes').first()).toContainText('бел24x23');
    const pages = await printed(page, context, ti, `notes-${per}`);
    const words = pages.flat().map((w) => w.word);
    for (const n of [24, 130]) expect(note(n).split('\n').filter((w) => words.filter((x) => x === w).length !== 1), `${per} on a page`).toEqual([]);
    expect(new Set(words.filter((w) => w.startsWith('слайд'))).size).toBe(3);
    const height = (per === 1 ? 210 : 297) * (72 / 25.4);
    for (const [i, p] of pages.entries()) {
      expect(p.length, `page ${i + 1} of ${per} on a page isn't empty`).toBeGreaterThan(0);
      expect(Math.min(...p.map((w) => w.top)), `page ${i + 1}: a margin above`).toBeGreaterThan(20);
      expect(Math.max(...p.map((w) => w.bottom)), `page ${i + 1}: and below`).toBeLessThan(height - 20);
    }
  }
});

test('what is placed on a slide is printed, also with a title slide in front; a lost picture is asked about', async ({ page, api, lang, t }, ti) => {
  only1280(ti);
  const song = await api.songByTitle('Amazing Grace');
  const ref = { song_id: song.source_id, key: 'v1' };
  await api.patchSettings({ song_add_first_slide: 'title' });
  await api.put('/api/slide-items', { ...ref, items: [{ ...newItem('text', 'Добре дошли'), id: 'x' }] });
  await api.addSongs('Amazing Grace');
  expect((await api.state()).service[0].slides[0].tag).toBe('T');
  await openConsole(page, lang);
  await deck(page, t);
  await expect(paper(page).locator('.placed').first()).toHaveText('Добре дошли');
  // A picture that isn't there.
  await paper(page).locator('.stage').first().evaluate((el) => el.insertAdjacentHTML('afterbegin', '<img src="/api/pictures/file?path=nowhere" alt="">'));
  await page.evaluate(() => (document.querySelector('.pd-preview').contentWindow.print = () => (window.printed = (window.printed ?? 0) + 1)));
  await page.locator('.pd-btn.primary').click();
  await expect(page.getByRole('alertdialog')).toContainText('Amazing Grace');
  expect(await page.evaluate(() => window.printed)).toBeUndefined();
  await page.getByRole('button', { name: t('print_anyway') }).click();
  await expect.poll(() => page.evaluate(() => window.printed)).toBe(1);
  await api.put('/api/slide-items', { ...ref, items: [] });
});

test('the lines of a printed slide are those of the projector', async ({ page, api, lang, t }, ti) => {
  only1280(ti);
  await api.addSongs('Amazing Grace');
  await api.goLive(0);
  /** The words of each line as drawn. */
  const lines = (el) => {
    const out = [];
    const walk = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    for (let n; (n = walk.nextNode()); ) {
      for (const m of n.data.matchAll(/\S+/g)) {
        const r = n.ownerDocument.createRange();
        r.setStart(n, m.index);
        r.setEnd(n, m.index + m[0].length);
        const top = Math.round(r.getBoundingClientRect().top);
        if (!out.length || Math.abs(out.at(-1).top - top) > 3) out.push({ top, words: [] });
        out.at(-1).words.push(m[0]);
      }
    }
    return out.map((l) => l.words.join(' '));
  };
  await page.goto('/display');
  const main = page.locator('.main-text').first();
  await expect(main).toBeVisible();
  const projector = await main.evaluate(lines);
  await openConsole(page, lang);
  await deck(page, t);
  await page.locator('.pd-row select').selectOption('1');
  await expect(paper(page).locator('.box').first()).toBeVisible();
  // (Drawn again when the theme is here.)
  await expect.poll(() => paper(page).locator('.slide .box').first().evaluate(lines)).toEqual(projector);
});

test('the slides of one song, from its right-click menu', async ({ page, api, lang, t }, ti) => {
  only1280(ti);
  await api.addSongs('Велик е Бог');
  const song = await api.songByTitle('Amazing Grace');
  await openConsole(page, lang);
  await page.locator('.library-panel .compact-row', { hasText: 'Amazing Grace' }).first().click({ button: 'right' });
  await page.getByRole('menuitem', { name: t('print_slides') }).click();
  await expect(paper(page).locator('.slide')).toHaveCount(song.slides.length);
  await expect(page.locator('.pd-layout')).toHaveCount(0);
  await page.evaluate(() => {
    const win = document.querySelector('.pd-preview').contentWindow;
    win.print = () => (window.printed = [...win.document.images].every((i) => i.complete));
  });
  await page.locator('.pd-btn.primary').click();
  await expect.poll(() => page.evaluate(() => window.printed)).toBe(true);
});

test.describe('Show', () => {
  test.use({ layout: 'show' });
  test('cards with large text, and back to the exact slides', async ({ page, api, lang, t }, ti) => {
    await api.addSongs('Amazing Grace', 'Велик е Бог');
    await openConsole(page, lang);
    const face = page.locator('.show-scroll .sg-card').first();
    await expect(face.locator('.sg-stage')).toBeVisible();
    const toggle = async () => {
      await page.locator('.menubar .menu-trigger').nth(1).click();
      await page.getByRole('menuitemcheckbox', { name: t('view_text_cards') }).click();
      await page.keyboard.press('Escape');
    };
    await toggle();
    await expect(face.locator('.sg-stage')).toHaveCount(0);
    expect(await face.locator('.sg-words').evaluate((el) => parseFloat(getComputedStyle(el).fontSize))).toBeGreaterThanOrEqual(16);
    expect(await face.locator('.sg-face').evaluate((el) => el.scrollHeight <= el.clientHeight + 1)).toBe(true);
    await evidence(page, ti, 'text-cards');
    await page.reload();
    await expect(face.locator('.sg-words')).toBeVisible();
    await toggle();
    await expect(face.locator('.sg-stage')).toBeVisible();
  });
});
