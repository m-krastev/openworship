// The speaker notes of a presentation: large on /stage, and nowhere the hall can see them.
import { test, expect, openConsole, dataDir, evidence } from './helpers.js';
import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';

/** A PDF of blank pages, the second object being the list of them. */
function pdf(pages) {
  const kids = Array.from({ length: pages }, (_, i) => `${i + 3} 0 R`).join(' ');
  const objects = ['<</Type/Catalog/Pages 2 0 R>>', `<</Type/Pages/Kids[${kids}]/Count ${pages}>>`, ...Array(pages).fill('<</Type/Page/Parent 2 0 R/MediaBox[0 0 160 90]>>')];
  let out = '%PDF-1.4\n';
  const at = objects.map((o, i) => {
    const pos = out.length;
    out += `${i + 1} 0 obj${o}endobj\n`;
    return `${String(pos).padStart(10, '0')} 00000 n \n`;
  });
  return `${out}xref\n0 ${objects.length + 1}\n0000000000 65535 f \n${at.join('')}trailer<</Size ${objects.length + 1}/Root 1 0 R>>\nstartxref\n${out.length}\n%%EOF`;
}

/** An Impress file with these notes, and what "LibreOffice" makes of it: no page for a hidden slide. */
function odp(name, slides) {
  const esc = (s) => s.replace(/[&<]/g, (c) => (c === '&' ? '&amp;' : '&lt;'));
  const page = ({ notes, hidden }) =>
    `<draw:page draw:style-name="${hidden ? 'dp2' : 'dp1'}"><presentation:notes><draw:frame presentation:class="notes"><draw:text-box>${notes.split('\n').map((l) => `<text:p>${esc(l)}</text:p>`).join('')}</draw:text-box></draw:frame></presentation:notes></draw:page>`;
  const xml = `<office:document-content xmlns:office="o" xmlns:draw="d" xmlns:text="t" xmlns:style="s" xmlns:presentation="p"><office:automatic-styles><style:style style:name="dp2"><style:drawing-page-properties presentation:visibility="hidden"/></style:style></office:automatic-styles><office:body><office:presentation>${slides.map(page).join('')}</office:presentation></office:body></office:document-content>`;
  const file = path.join(dataDir(), '..', name);
  execFileSync('python3', ['-I', '-c', 'import sys, zipfile\nwith zipfile.ZipFile(sys.argv[1], "w") as z: z.writestr("content.xml", sys.stdin.read())', file], { input: xml });
  fs.writeFileSync(`${file}.pdf`, pdf(slides.filter((s) => !s.hidden).length));
  return file;
}

test('speaker notes: on the stage when switched on, never on the projector or in OBS', async ({ page, api, lang, t }, ti) => {
  const words = lang === 'bg'
    ? ['Поздрав към гостите & новите.\nРазкажи историята за\u00a0лодката — кратко!', 'СКРИТ СЛАЙД', 'Молитва накрая.\n' + 'Не бързай, остави време за тишина. '.repeat(60)]
    : ['Welcome the guests & newcomers.\nTell the story of the boat, briefly!', 'HIDDEN SLIDE', 'Close with prayer.\n' + 'No hurry, leave some time for silence. '.repeat(60)];
  const file = odp(`talk-${lang}.odp`, [{ notes: words[0] }, { notes: words[1], hidden: true }, { notes: words[2] }]);
  const { items } = await api.post('/api/presentations/add', { paths: [file] }).then(() => api.get('/api/presentations'));
  const entry = items.find((i) => i.name === path.basename(file));
  const { item } = await api.post('/api/presentations/item', { ids: [entry.id] });
  expect(item.slides).toHaveLength(2);
  await api.post('/api/live', { item, slide_index: 0 });

  await page.goto('/stage');
  await expect(page.locator('.stage-root .counter')).toHaveText('1 / 2');
  await expect(page.locator('.speaker')).toHaveCount(0); // off by default

  // Settings > Content.
  await openConsole(page, lang);
  await page.keyboard.press('Control+Comma');
  await page.locator('.dlg-nav button[data-tab="content"]').click();
  const row = page.locator('.ow-row', { hasText: t('settings_stage_speaker_notes') });
  await row.locator('.ow-switch').check();
  await row.scrollIntoViewIfNeeded();
  await evidence(page, ti, 'speaker-notes-setting');
  await api.patchSettings({ stage_speaker_notes: true });

  await page.goto('/stage');
  const notes = page.locator('.stage-root .speaker');
  await expect(notes).toHaveText(words[0]);
  expect(await notes.evaluate((n) => parseFloat(getComputedStyle(n).fontSize))).toBeGreaterThan(30);
  await evidence(page, ti, 'speaker-notes');

  // The hidden slide has no page: the second page's notes are the third slide's. Long ones scroll.
  await api.post('/api/live/slide/1');
  await expect(notes).toContainText(words[2].slice(0, 15));
  await page.waitForTimeout(150);
  expect(await notes.evaluate((n) => [parseFloat(getComputedStyle(n).fontSize) >= 20, n.scrollHeight > n.clientHeight])).toEqual([true, true]);
  await evidence(page, ti, 'speaker-notes-long');

  // Nothing of it reaches the pages the hall sees.
  for (const url of ['/display', '/obs', '/chords']) {
    const got = [];
    const listen = (ws) => ws.on('framereceived', (f) => got.push(String(f.payload)));
    page.on('websocket', listen);
    await page.goto(url);
    await expect.poll(() => got.some((m) => m.includes('team_notes')), { message: url }).toBe(true);
    page.off('websocket', listen);
    expect(got.join(''), url).not.toContain(words[2].slice(0, 15));
  }

  // Another item: its text again.
  await api.post('/api/live', { item: await api.songByTitle((await api.get('/api/songs?q=&limit=5'))[0].title), slide_index: 0 });
  await page.goto('/stage');
  await expect(page.locator('.current-text')).not.toHaveText('');
  await expect(notes).toHaveCount(0);
});

test('stage: the clock and the blank badge in the language of the program', async ({ page, api, t }) => {
  await api.post('/api/live', { item: await api.songByTitle('Велик е Бог'), slide_index: 0 });
  await api.patchSettings({ stage_show_clock: true });
  await page.goto('/stage');
  await expect(page.locator('.clock')).toHaveText(/^\d\d:\d\d:\d\d( ч\.)?$/);
  for (const mode of ['black', 'theme', 'desktop', 'clear_text']) {
    await api.mask(mode);
    await expect(page.locator('.mask-badge')).toHaveText(t(`mask_${mode}`).toUpperCase());
  }
});
