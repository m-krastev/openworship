// Planning Center, against the mock (scripts/pco_mock.py, started by e2e/server.mjs): connect in
// Settings, browse the plans in the library, add a plan to the service. Never the real service.
import { test, expect, openConsole, clippedIn, evidence } from './helpers.js';

test.afterEach(async ({ api }) => {
  await api.del('/api/pco/config').catch(() => {});
});

test('connect, browse plans, add a plan to the service', async ({ page, api, lang, t }, ti) => {
  page.on('dialog', (d) => d.accept());
  const status = await api.get('/api/pco/status');
  expect(status.configured).toBe(false);
  await openConsole(page, lang);
  await page.keyboard.press('Control+Comma');
  await page.locator('.dlg-nav button[data-tab="integrations"]').click();
  // A wrong secret is refused with a message, nothing saved.
  await page.locator(`.dlg-pane input[placeholder="${t('pco_application_id')}"]`).fill('mock-app');
  await page.locator(`.dlg-pane input[placeholder="${t('pco_secret')}"]`).fill('wrong');
  await page.locator('.dlg-pane .col-fields .ow-btn.primary').click();
  await expect(page.locator('.ow-dialog-foot .dlg-msg')).toBeVisible();
  expect((await api.get('/api/pco/status')).configured).toBe(false);
  await page.locator(`.dlg-pane input[placeholder="${t('pco_secret')}"]`).fill('mock-secret');
  await page.locator('.dlg-pane .col-fields .ow-btn.primary').click();
  await expect(page.locator('.dlg-pane .pco-connected')).toBeVisible();
  expect(await clippedIn(page, '.dlg-window')).toEqual([]);
  await page.locator('.ow-dialog-foot .ow-btn').last().click();

  // The library gets a Planning Center tab with the plans.
  await page.reload();
  const tab = page.locator('.library-panel .tabs button').nth(4);
  await expect(tab).toBeVisible();
  await tab.click();
  const plan = page.locator('.library-panel .prow').first();
  await expect(plan).toBeVisible({ timeout: 15_000 });
  expect(await clippedIn(page, '.library-panel')).toEqual([]);
  await evidence(page, ti, 'pco-plans');
  if (!ti.project.name.endsWith('1280')) return;

  await plan.locator('.row-act').first().click();
  const st = await api.waitState((s) => s.service.length > 0, 'the plan in the service', 15_000);
  expect(st.service.length).toBeGreaterThan(0);
  // Opening a plan lists its items.
  await plan.click();
  await expect(page.locator('.library-panel .planbar')).toBeVisible();
  expect(await clippedIn(page, '.library-panel')).toEqual([]);
});
