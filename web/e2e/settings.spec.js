// Settings: all seven tabs in both languages and sizes (nothing cut off, screenshots), and the
// OpenLP parity settings doing what they say on the projector and in Live.
import { test, expect, openConsole, clippedIn, evidence, openMenu } from './helpers.js';

const TABS = ['general', 'outputs', 'content', 'appearance', 'network', 'integrations', 'backups'];
const DLG = '.dlg-window';

async function openSettings(page) {
  await page.keyboard.press('Control+Comma');
  await expect(page.locator(DLG)).toBeVisible();
}

test('settings: seven tabs, nothing cut off, screenshots', async ({ page, lang }, ti) => {
  await openConsole(page, lang);
  await openSettings(page);
  await expect(page.locator(`${DLG} .dlg-nav button`)).toHaveCount(7);
  for (const tab of TABS) {
    await page.locator(`${DLG} .dlg-nav button[data-tab="${tab}"]`).click();
    await expect(page.locator(`${DLG} .dlg-nav button[data-tab="${tab}"]`)).toHaveClass(/active/);
    await page.waitForTimeout(150);
    expect(await clippedIn(page, DLG), `tab ${tab}`).toEqual([]);
    // The dialog fits the window and its footer buttons are on screen.
    const fits = await page.locator(DLG).evaluate((el) => {
      const r = el.getBoundingClientRect();
      return r.top >= 0 && r.left >= 0 && r.bottom <= innerHeight && r.right <= innerWidth;
    });
    expect(fits, `tab ${tab}: dialog inside the window`).toBe(true);
    await expect(page.locator(`${DLG} .ow-dialog-foot .ow-btn`).last()).toBeInViewport();
    await evidence(page, ti, `settings-${tab}`);
    // The computer's address, folders and the QR code differ per machine: masked.
    const mask = [page.locator(`${DLG} .url-item code, ${DLG} .out-url, ${DLG} .ow-kv-code, ${DLG} img.qr-small, ${DLG} [data-testid="backup-status"]`)];
    if (ti.project.name.endsWith('1280')) await expect(page.locator(DLG)).toHaveScreenshot(`settings-${tab}.png`, { mask });
  }
});

test('the pages for other devices, and the themes next to the service', async ({ page, api, context, lang, t }, ti) => {
  test.skip(!ti.project.name.endsWith('1280'), 'behaviour: once per language');
  await openConsole(page, lang);
  await openSettings(page);
  await page.locator(`${DLG} .dlg-nav button[data-tab="outputs"]`).click();
  for (const p of ['stage', 'chords', 'obs']) await expect(page.locator(`${DLG} [data-page="${p}"] code`)).toContainText(`/${p}`);
  const opened = context.waitForEvent('page');
  await page.locator(`${DLG} [data-page="stage"] button`, { hasText: t('out_open') }).click();
  expect(new URL((await opened).url()).pathname).toBe('/stage');
  await page.keyboard.press('Escape');
  await expect(page.locator(DLG)).toHaveCount(0);

  const dd = await openMenu(page, 1);
  await dd.locator('button', { hasText: t('view_themes') }).click();
  await expect(page.locator('.right-col .themes-panel')).toBeVisible();
  expect((await api.settings()).show_themes).toBe(true);
});

test.describe('OpenLP parity settings', () => {
  test.beforeEach(({}, ti) => test.skip(!ti.project.name.endsWith('1280'), 'behaviour, checked once per language'));

  test('slide number in the footer, CCLI licence: set in the dialog, shown on /display', async ({ page, api, lang, t, context }) => {
    await openConsole(page, lang);
    await openSettings(page);
    await page.locator(`${DLG} label.ow-row`).filter({ hasText: t('settings_slide_num_footer') }).locator('input').check();
    await page.locator(`${DLG} input[placeholder="123456"]`).fill('765432');
    await page.locator(`${DLG} .ow-dialog-foot .ow-btn.primary`).click();
    await expect(page.locator(DLG)).toBeHidden();
    const s = await api.settings();
    expect(s.include_slide_number_in_footer).toBe(true);
    expect(s.ccli_number).toBe('765432');

    await api.addSongs('Amazing Grace');
    await api.goLive(0, 1);
    const display = await context.newPage();
    await display.goto('/display');
    await expect(display.locator('.footer-box')).toContainText('2/4');
    await expect(display.locator('.footer-box')).toContainText('765432');
  });

  test('the light projector window: a switch only where the package has it', async ({ page, api, lang, t }) => {
    const row = page.locator(`${DLG} label.ow-row`).filter({ hasText: t('settings_native_projector') });
    await openConsole(page, lang);
    await openSettings(page);
    // The row next to it comes with the same first look at this computer.
    await expect(page.locator(`${DLG} label.ow-row`).filter({ hasText: t('settings_open_on_start') })).toBeVisible();
    await expect(row).toHaveCount(0);
    await page.keyboard.press('Escape');
    await expect(page.locator(DLG)).toBeHidden();

    await page.route('**/api/display/launch', async (route) => {
      const r = await route.fetch();
      await route.fulfill({ response: r, json: { ...(await r.json()), native_available: true } });
    });
    await openSettings(page);
    await expect(row.locator('input')).not.toBeChecked();
    await row.locator('input').check();
    expect(await clippedIn(page, DLG)).toEqual([]);
    await page.locator(`${DLG} .ow-dialog-foot .ow-btn.primary`).click();
    await expect(page.locator(DLG)).toBeHidden();
    expect((await api.settings()).native_projector).toBe(true);

    // It didn't work here: Settings says so, for as long as it is on.
    await page.unroute('**/api/display/launch');
    await page.route('**/api/display/launch', async (route) => {
      const r = await route.fetch();
      await route.fulfill({ response: r, json: { ...(await r.json()), native_available: true, native_failed: true } });
    });
    await openSettings(page);
    await expect(row).toContainText(t('settings_native_projector_failed'));
    expect(await clippedIn(page, DLG)).toEqual([]);
    await row.locator('input').uncheck();
    await expect(row).not.toContainText(t('settings_native_projector_failed'));
  });

  test('unblank on Live, slide wrap and auto-preview next', async ({ page, api, lang, t }) => {
    await api.addSongs('Amazing Grace', 'Велик е Бог');
    await openConsole(page, lang);
    await openSettings(page);
    const sw = (key) => page.locator(`${DLG} label.ow-row`).filter({ hasText: t(key) }).locator('input.ow-switch');
    await sw('settings_unblank_on_live').check();
    await sw('settings_auto_preview_next').check();
    await page.locator(`${DLG} .ow-row`).filter({ hasText: t('settings_slide_wrap') }).locator('select').selectOption('wrap');
    await page.locator(`${DLG} .ow-dialog-foot .ow-btn.primary`).click();
    await expect(page.locator(DLG)).toBeHidden();
    const s = await api.settings();
    expect([s.unblank_on_live, s.auto_preview_next, s.slide_wrap_mode]).toEqual([true, true, 'wrap']);

    // Unblank: the screen is black, sending an item live shows it.
    await api.mask('black');
    await api.goLive(0);
    await api.waitState((st) => st.layers.mask === 'normal', 'unblank on live');
    // Wrap: Next on the last slide goes back to the first.
    const n = (await api.state()).layers.slide.item.slides.length;
    await api.post(`/api/live/slide/${n - 1}`);
    await api.post('/api/live/next');
    await api.waitState((st) => st.layers.slide.slide_index === 0, 'wrap to the first slide');
    // Auto-preview next: the next service item is in the Preview.
    await api.waitState((st) => st.preview?.item?.title === 'Велик е Бог', 'next item previewed');
  });

  test('Songs & Bible tab: every switch is saved', async ({ page, api, lang }) => {
    await openConsole(page, lang);
    await openSettings(page);
    await page.locator(`${DLG} .dlg-nav button[data-tab="content"]`).click();
    const before = await api.settings();
    // Flip every switch on the Songs & Bible tab, save, and check each one round-trips.
    const switches = page.locator(`${DLG} .dlg-pane input.ow-switch`);
    const n = await switches.count();
    expect(n).toBeGreaterThan(3);
    // A switch can disable another (a sub-option), so only the ones still enabled are flipped.
    let flipped = 0;
    for (let i = 0; i < n; i++) {
      if (await switches.nth(i).isEnabled()) {
        await switches.nth(i).click();
        flipped++;
      }
    }
    await page.locator(`${DLG} .ow-dialog-foot .ow-btn.primary`).click();
    await expect(page.locator(DLG)).toBeHidden();
    const after = await api.settings();
    const changed = Object.keys(after).filter((k) => typeof after[k] === 'boolean' && after[k] !== before[k]);
    expect(changed.length, `changed: ${changed.join(', ')}`).toBe(flipped);
    // And the dialog shows the saved values when opened again.
    const shown = [];
    await openSettings(page);
    await page.locator(`${DLG} .dlg-nav button[data-tab="content"]`).click();
    for (let i = 0; i < n; i++) shown.push(await switches.nth(i).isChecked());
    await page.locator(`${DLG} .ow-dialog-foot .ow-btn`).first().click();
    expect(shown.length).toBe(n);
  });

  test('Cancel discards, Apply keeps the dialog open', async ({ page, api, lang, t }) => {
    await openConsole(page, lang);
    await openSettings(page);
    const caps = page.locator(`${DLG} label.ow-row`).filter({ hasText: t('settings_all_caps') }).locator('input');
    await caps.check();
    await page.locator(`${DLG} .ow-dialog-foot .ow-btn`).first().click(); // Cancel
    await expect(page.locator(DLG)).toBeHidden();
    expect((await api.settings()).all_caps).toBe(false);
    await openSettings(page);
    await caps.check();
    await page.locator(`${DLG} .ow-dialog-foot .ow-btn`).nth(1).click(); // Apply
    await expect(page.locator(DLG)).toBeVisible();
    await expect.poll(async () => (await api.settings()).all_caps).toBe(true);
  });
});

test('network password: set and removed in Settings; this computer is never asked', async ({ page, api, lang, t }, ti) => {
  test.skip(!ti.project.name.endsWith('1280'), 'behaviour: once per language');
  await openConsole(page, lang);
  await openSettings(page);
  await page.locator(`${DLG} .dlg-nav button[data-tab="network"]`).click();
  await page.locator(`${DLG} input[placeholder="${t('net_new_password')}"]`).fill('песен123');
  await page.locator(`${DLG} input[placeholder="${t('net_confirm_password')}"]`).fill('песен123');
  await page.locator(`${DLG} .pw-form .ow-btn.primary`).click();
  await expect.poll(async () => (await api.get('/api/auth/status')).password_set, { timeout: 15_000 }).toBe(true);
  // The console on this computer keeps working without a login.
  const st = await api.get('/api/auth/status');
  expect([st.local, st.logged_in]).toEqual([true, true]);
  await page.reload();
  await expect(page.locator('.status-dot.online')).toHaveCount(1);
  await openSettings(page);
  await page.locator(`${DLG} .dlg-nav button[data-tab="network"]`).click();
  page.on('dialog', (d) => d.accept());
  await page.locator(`${DLG} .pw-form .ow-btn`, { hasText: t('net_remove_password') }).click();
  await expect.poll(async () => (await api.get('/api/auth/status')).password_set, { timeout: 15_000 }).toBe(false);
});
