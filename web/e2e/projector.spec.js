// What reaches the projector (/display) and the stage (/stage, /chords) when the operator goes
// live, blanks, shows the theme or the desktop, raises an alert or switches an overlay on.
import { test, expect, openConsole, chooseLayout, evidence } from './helpers.js';
import { newItem } from '../src/lib/layoutItems.js';

const behaviourOnly = (ti) => test.skip(!ti.project.name.endsWith('1280'), 'behaviour: once per language');

async function openDisplay(context) {
  const display = await context.newPage();
  await display.goto('/display');
  await expect(display.locator('.display-fullscreen')).toBeVisible();
  return display;
}

test('Preview → Live → projector, and the Live toolbar masks (Classic)', async ({ page, api, lang, t, context }, ti) => {
  behaviourOnly(ti);
  await openConsole(page, lang);
  // A double click in the library puts the song in the Preview; Enter sends it live.
  await page.locator('.library-panel .compact-row', { hasText: 'Велик е Бог' }).dblclick();
  await api.waitState((s) => s.preview?.item?.title === 'Велик е Бог', 'song previewed');
  await page.evaluate(() => document.activeElement?.blur());
  await page.keyboard.press('Enter');
  await api.waitState((s) => s.layers.slide.item?.title === 'Велик е Бог', 'song live');

  const display = await openDisplay(context);
  const text = display.locator('.main-box:not([inert]) .main-text');
  const black = display.locator('.black-mask.active');
  await expect(text).toContainText('Велик е Бог, велик е Той');
  await page.keyboard.press('ArrowDown');
  await expect(text).toContainText('Пея аз');

  const tb = page.locator('.live-panel .deck-toolbar .mask-row');
  const btn = (key) => tb.locator(`button[title^="${t(key)}"]`);
  await btn('blank_screen').click();
  await expect(black).toHaveCount(1);
  await btn('show_slide').click();
  await expect(black).toHaveCount(0);
  await expect(text).toBeVisible();
  await btn('blank_theme').click();
  await expect(text).toHaveCount(0);
  await expect(black).toHaveCount(0);
  await btn('show_desktop').click();
  // A browser can't show the computer's desktop: the projector page goes black instead.
  await expect(black).toHaveCount(1);
  await btn('show_desktop').click();
  await expect(black).toHaveCount(0);
  await expect(text).toContainText('Пея аз');
});

test('Show layout: a click on a card goes live, the mask buttons drive the projector', async ({ page, api, lang, t, context }, ti) => {
  behaviourOnly(ti);
  await api.addSongs('Amazing Grace', 'Велик е Бог');
  await openConsole(page, lang);
  await chooseLayout(page, 'show');
  const display = await openDisplay(context);
  await page.locator('.show-block[data-row="1"] .sg-card[data-idx="4"]').click();
  await expect(display.locator('.main-text')).toContainText('Свят, свят, свят');
  // (Black covers the words; they stay under it.)
  for (const [cls, black, text] of [['mask-black', 1, 1], ['mask-theme', 0, 0], ['mask-normal', 0, 1]]) {
    await page.locator(`.show-side .${cls}`).click();
    await expect(display.locator('.black-mask.active')).toHaveCount(black);
    await expect(display.locator('.main-text')).toHaveCount(text);
  }
  // While the projector is black the console never says the slide is on it.
  const badge = page.locator('.show-block[data-row="1"] .deck-badge');
  await expect(badge).toHaveText(t('show_item_live'));
  await page.locator('.show-side .mask-black').click();
  await expect(badge).toHaveText(t('mask_black'));
  await expect(badge).toHaveClass(/amber/);
  await page.locator('.show-side .mask-normal').click();
  await expect(badge).toHaveText(t('show_item_live'));
});

test('projector page: screenshot of a live song', async ({ page, api, context }, ti) => {
  test.skip(!ti.project.name.startsWith('en'), 'the projector page has no UI text');
  await api.addSongs('Велик е Бог');
  await api.goLive(0, 1);
  const display = await context.newPage();
  await display.goto('/display');
  await expect(display.locator('.main-text')).toContainText('Пея аз');
  await evidence(display, ti, 'display');
  await expect(display).toHaveScreenshot('display.png');
});

test('chords: on the stage and chords pages only, never on the projector', async ({ page, api, context }, ti) => {
  behaviourOnly(ti);
  await api.addSongs('Хвала с акорди');
  await api.goLive(0);
  const display = await openDisplay(context);
  await expect(display.locator('.main-text')).toContainText('Хвалете с радост Божия Цар');
  await expect(display.locator('.main-text')).not.toContainText('[');
  await expect(display.locator('.main-text')).not.toContainText('Em');
  // The console's switch shows them on /stage for every device that follows it.
  await api.patchSettings({ stage_show_chords: true });
  await page.goto('/stage');
  await expect(page.locator('.chord-line .chord', { hasText: 'Em' }).first()).toBeVisible();
});

test('alerts: F7, type, show on the projector, clear', async ({ page, api, lang, t, context }, ti) => {
  await openConsole(page, lang);
  await page.keyboard.press('F7');
  const dlg = page.locator('.alerts-modal');
  await expect(dlg).toBeVisible();
  const { clippedIn } = await import('./helpers.js');
  expect(await clippedIn(page, '.alerts-modal')).toEqual([]);
  await evidence(page, ti, 'alerts');
  behaviourOnly(ti);
  const display = await openDisplay(context);
  await dlg.locator('input.input').first().fill('Колата с номер СТ 1234 АВ да се премести');
  await dlg.locator('.ow-dialog-foot .btn').nth(2).click(); // Display
  await expect(display.locator('.prop-alert')).toHaveText('Колата с номер СТ 1234 АВ да се премести');
  await dlg.locator('.ow-dialog-foot .btn').first().click(); // Clear
  await expect(display.locator('.prop-alert')).toHaveCount(0);
  // Saved alerts are listed and can be shown again with a double click.
  await dlg.locator('.row-gap.wrap .btn').nth(1).click(); // Save
  await expect(dlg.locator('.alerts-list .row-title')).toHaveText(['Колата с номер СТ 1234 АВ да се премести']);
  await dlg.locator('.alerts-list .row-main').dblclick();
  await expect(display.locator('.prop-alert')).toBeVisible();
  await api.post('/api/alerts/show', { text: null });
  for (const a of await api.get('/api/alerts')) await api.del(`/api/alerts/${a.id}`);
});

test('a transparent output under Black and Desktop shows nothing at all', async ({ api, context }, ti) => {
  behaviourOnly(ti);
  const id = `o-clear-${ti.project.name}`;
  await api.put(`/api/overlays/${id}`, { id, name: 'x', items: [{ ...newItem('text', 'Добре дошли!'), id: 'i1' }], obs: false, hide_when_done: false });
  await api.put('/api/outputs/clear', { id: 'clear', name: 'Clear', background: 'transparent' });
  await api.addSongs('Amazing Grace');
  await api.goLive(0);
  await api.post(`/api/overlays/${id}/active`, { on: true });
  await api.post('/api/alerts/show', { text: 'Кола' });
  const page = await context.newPage();
  await page.goto('/display/clear');
  const [text, alert] = [page.locator('.ow-items .ow-text'), page.locator('.prop-alert')];
  for (const [mask, n] of [['normal', 1], ['black', 0], ['theme', 1], ['desktop', 0], ['normal', 1]]) {
    await api.mask(mask);
    await expect(text, mask).toHaveCount(n);
    await expect(alert, mask).toHaveCount(n);
  }
  await api.post('/api/alerts/show', { text: null });
  await api.del(`/api/overlays/${id}`);
  await api.del('/api/outputs/clear');
});

test('overlays: switched on in the panel, shown over the slide on the projector', async ({ page, api, lang, context }, ti) => {
  behaviourOnly(ti);
  const id = `o-e2e-${lang}`;
  await api.put(`/api/overlays/${id}`, { id, name: 'Добре дошли', items: [{ ...newItem('text', 'Добре дошли!'), id: 'i1' }], obs: false, hide_when_done: false });
  await api.addSongs('Amazing Grace');
  await api.goLive(0);
  await openConsole(page, lang);
  const display = await openDisplay(context);
  const row = page.locator(`.ov-row[data-overlay="${id}"]`);
  await row.locator('.ov-switch').click();
  await expect(display.locator('.ow-items .ow-text', { hasText: 'Добре дошли!' })).toBeVisible();
  await expect(display.locator('.main-text')).toContainText('Amazing grace');
  // Black hides the overlay too; Clear (theme) keeps it.
  await api.mask('black');
  await expect(display.locator('.black-mask.active')).toHaveCount(1);
  await api.mask('theme');
  await expect(display.locator('.ow-items .ow-text', { hasText: 'Добре дошли!' })).toBeVisible();
  await api.mask('normal');
  await row.locator('.ov-switch').click();
  await expect(display.locator('.ow-items .ow-text', { hasText: 'Добре дошли!' })).toHaveCount(0);
  // The ⋯ menu stays inside the window (it used to be cut by the panel).
  await row.locator('.ov-more-btn').click();
  const menu = page.locator('.ov-menu');
  await expect(menu).toBeVisible();
  await expect(menu.locator('button').last()).toBeInViewport({ ratio: 1 });
  await page.keyboard.press('Escape');
  await expect(menu).toHaveCount(0);
  await api.del(`/api/overlays/${id}`);
});

test('stage view: on screen, next, and the chords page transposes per device', async ({ page, api, browser, baseURL }, ti) => {
  await api.addSongs('Хвала с акорди', 'Велик е Бог');
  await api.goLive(0);
  await page.goto('/stage');
  await expect(page.locator('.current-box')).toContainText('Хвалете с радост');
  await expect(page.locator('.next-box')).toContainText('Алилуя');
  await evidence(page, ti, 'stage');
  if (ti.project.name.startsWith('en')) await expect(page).toHaveScreenshot('stage.png', { mask: [page.locator('.clock')] });
  behaviourOnly(ti);
  await api.post('/api/live/next');
  await expect(page.locator('.current-box')).toContainText('Алилуя');
  await expect(page.locator('.next-box .empty')).toBeVisible();

  // Another device: its own browser storage.
  const other = await browser.newContext({ baseURL });
  const chords = await other.newPage();
  await chords.goto('/chords');
  await expect(chords.locator('.key-name')).toHaveText('G');
  await expect(chords.locator('main.sheet .chord').first()).toHaveText('G');
  await chords.locator('.transpose .tool').nth(1).click(); // +
  await expect(chords.locator('.key-name')).toHaveText('Ab');
  await chords.locator('.transpose .tool').nth(1).click();
  await expect(chords.locator('.key-name')).toHaveText('A');
  await expect(chords.locator('main.sheet .chord').first()).toHaveText('A');
  // Another device (the /stage page) keeps the original key.
  await page.locator('.view-switch .tool').nth(2).click(); // Chords
  await expect(page.locator('.key-name')).toHaveText('G');
  await evidence(chords, ti, 'chords');
  await other.close();
});
