// The File and Tools entries that open a dialog of their own: importing a Bible, exporting songs,
// the usage report, macros, and the services opened last.
import { test, expect, answer, openConsole, pickFile } from './helpers.js';
import fs from 'node:fs';

test.beforeEach(({}, ti) => test.skip(!ti.project.name.endsWith('1280'), 'behaviour: once per language'));

const menu = async (page, name, ...entries) => {
  await page.locator('.menu-trigger', { hasText: name }).click();
  for (const e of entries) await page.getByRole('menuitem', { name: e, exact: true }).click();
};

test('Import > Bible: a file becomes a Bible that can be searched at once', async ({ page, api, lang, t }, ti) => {
  const file = ti.outputPath(`Я проба ${lang}.csv`);
  fs.writeFileSync(file, 'Битие,1,1,В начало\n1 Петрово,1,1,Петър апостол\nTobit,1,1,Tobit');
  await openConsole(page, lang);
  await menu(page, t('menu_file'), t('menu_import'), t('import_bible_menu'));
  const dlg = page.getByRole('dialog');
  await page.screenshot({ path: ti.outputPath('bible.png') });
  await dlg.locator('input[type=file]').setInputFiles(file);
  await dlg.getByRole('button', { name: t('bible_import_go') }).click();
  await expect(dlg.locator('.bi-ok')).toBeVisible();
  const bible = (await api.get('/api/bibles')).find((b) => b.name === `Я проба ${lang}`);
  expect([bible.book_count, bible.verse_count]).toEqual([3, 3]);
  const found = await api.get(`/api/bibles/${encodeURIComponent(bible.id)}/lookup?ref=${encodeURIComponent('1 Петрово 1:1')}`);
  expect(JSON.stringify(found)).toContain('Петър апостол');
  await dlg.getByRole('radio', { name: t('bible_import_mode_web') }).or(dlg.getByText(t('bible_import_mode_web'), { exact: true })).first().click();
  await page.screenshot({ path: ti.outputPath('bible-web.png') });
});

test('Recent Services: a service opened from a file can be opened again, and the list cleared', async ({ page, api, lang, t }, ti) => {
  await api.addSongs('Велик е Бог');
  const file = ti.outputPath('неделя.json');
  fs.writeFileSync(file, JSON.stringify((await api.state()).service));
  await openConsole(page, lang);
  const rows = page.locator('.service-panel .service-item-row');
  pickFile(null); // closed without choosing: nothing changes
  await page.keyboard.press('Control+O');
  await answer(page); // the service isn't saved: it asks before the file is chosen
  await expect(rows).toHaveCount(1);
  await api.post('/api/service/clear');
  await expect(rows).toHaveCount(0);
  pickFile(file);
  await page.keyboard.press('Control+O');
  await expect(rows).toHaveCount(1);
  await api.post('/api/service/clear');
  await expect(rows).toHaveCount(0);
  await menu(page, t('menu_file'), t('recent_services'));
  await page.screenshot({ path: ti.outputPath('recent.png') });
  await page.getByRole('menuitem', { name: /неделя/ }).click();
  await expect(rows).toHaveCount(1);
  await menu(page, t('menu_file'), t('recent_services'), t('recent_services_clear'));
  await menu(page, t('menu_file'), t('recent_services'));
  await expect(page.getByRole('menuitem', { name: t('recent_services_empty') })).toBeVisible();
});

test('Export Songs, the usage report and the macros open', async ({ page, lang, t }, ti) => {
  await openConsole(page, lang);
  await menu(page, t('menu_file'), t('export_songs'));
  await page.screenshot({ path: ti.outputPath('export.png') });
  const [zip] = await Promise.all([page.waitForEvent('download'), page.getByRole('dialog').getByRole('button', { name: t('export_download_zip') }).click()]);
  expect(fs.statSync(await zip.path()).size).toBeGreaterThan(500);
  await expect(page.getByRole('dialog')).toHaveCount(0);

  await menu(page, t('menu_tools'), t('songs'), t('usage_report_menu'));
  await expect(page.getByRole('dialog').getByRole('button', { name: t('usage_delete_before_btn') })).toBeVisible();
  await page.screenshot({ path: ti.outputPath('usage.png') });
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toHaveCount(0);

  await menu(page, t('menu_tools'), t('stage_timers_macros'));
  await page.getByRole('dialog').getByRole('button', { name: t('manage_macros') }).click();
  await expect(page.getByRole('dialog')).toBeVisible();
  await page.screenshot({ path: ti.outputPath('macros.png') });
});

test('a song\'s chord sheet opens from its right-click menu', async ({ page, lang, t }, ti) => {
  await openConsole(page, lang);
  await page.getByText('Хвала с акорди').first().click({ button: 'right' });
  await page.getByRole('menuitem', { name: t('print_chord_sheet') }).click();
  const dlg = page.getByRole('dialog');
  await expect(dlg).toContainText(t('cs_transpose'));
  await expect(dlg).not.toContainText(t('cs_loading'));
  await page.screenshot({ path: ti.outputPath('chords.png') });
});
