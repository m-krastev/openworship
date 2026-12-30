// The phone page: the whole words of each slide, moving service items with a finger, and pulling
// down for a refresh without a box over the page.
import { test, expect, evidence } from './helpers.js';

test.use({ viewport: { width: 390, height: 760 }, hasTouch: true });

const long = { id: 'long', kind: 'custom', title: 'Дълъг текст', notes: '', slides: ['1', '2'].map((n) => ({ id: n, tag: n, openlp_key: null, section_type: 'other', text: Array.from({ length: 9 }, (_, i) => `Ред ${i + 1} на слайд ${n}`).join('\n'), raw_text: '', footer: null, verse_ref: null, bible_meta: null })) };

test('the slides are written out in full', async ({ page, api }, ti) => {
  await api.post('/api/live', { item: long, slide_index: 0 });
  await page.goto('/remote');
  const text = page.locator('.slide .text').first();
  await expect(text).toContainText('Ред 9 на слайд 1');
  expect(await text.evaluate((el) => el.scrollHeight <= el.clientHeight + 1)).toBe(true);
  await evidence(page, ti, 'remote-full-words');
});

test('a service item is dragged to another place', async ({ page, api, t }, ti) => {
  await api.addSongs('Amazing Grace', 'Велик е Бог', 'Хвала с акорди', 'Песен 01');
  await page.goto('/remote');
  await page.locator('.tabs button').nth(1).click();
  const titles = page.locator('.list .row-title');
  const handle = (i) => page.locator('.row').nth(i).getByRole('button', { name: t('remote_move') });
  // Only while editing: a thumb that scrolls the list moves nothing.
  await expect(handle(0)).toHaveCount(0);
  await page.getByRole('button', { name: t('remote_edit'), exact: true }).click();
  const from = await handle(0).boundingBox();
  const to = await handle(2).boundingBox();
  await page.mouse.move(from.x + 20, from.y + 20);
  await page.mouse.down();
  await page.mouse.move(from.x + 20, from.y + 60, { steps: 4 });
  await page.mouse.move(to.x + 20, to.y + 24, { steps: 8 });
  await expect(page.locator('.row.dragged')).toHaveCount(1);
  await evidence(page, ti, 'remote-dragging');
  await page.mouse.up();
  await expect(titles).toHaveText(['Велик е Бог', 'Хвала с акорди', 'Amazing Grace', 'Песен 01']);
  expect((await api.state()).service.map((i) => i.title)[2]).toBe('Amazing Grace');
  // It didn't go live, and nothing is left out of place.
  expect((await api.state()).layers.slide.item).toBeNull();
  await expect(page.locator('.row.dragged')).toHaveCount(0);
  await evidence(page, ti, 'remote-service');

  // With the keyboard; and let go where it was, nothing moves.
  await handle(0).focus();
  await page.keyboard.press('ArrowDown');
  await expect(titles.first()).toHaveText('Хвала с акорди');
  await handle(1).click();
  await expect(titles.nth(1)).toHaveText('Велик е Бог');

  // A key while the last drop is still on its way: it is about the item that is seen there.
  let first = true;
  await page.route('**/api/service/move', async (r) => {
    const slow = first;
    first = false;
    if (slow) await new Promise((done) => setTimeout(done, 700));
    await r.continue();
  });
  const [a, b] = [await handle(0).boundingBox(), await handle(2).boundingBox()];
  await page.mouse.move(a.x + 20, a.y + 20);
  await page.mouse.down();
  await page.mouse.move(b.x + 20, b.y + 24, { steps: 8 });
  await page.mouse.up();
  await expect(titles).toHaveText(['Велик е Бог', 'Amazing Grace', 'Хвала с акорди', 'Песен 01']);
  const sent = page.waitForRequest((r) => r.url().endsWith('/api/service/move') && r.postDataJSON().to === 1);
  await handle(0).focus();
  await page.keyboard.press('ArrowDown');
  const id = (await api.state()).service.find((i) => i.title === 'Велик е Бог').id;
  expect((await sent).postDataJSON().from).toBe(id);
});

test('a rest on the handle moves nothing, and a drag ends with its item', async ({ page, api, t }) => {
  const songs = Array.from({ length: 25 }, (_, i) => ({ ...long, id: `s${i}`, title: `Песен ${i}` }));
  for (const item of songs) await api.post('/api/service/add', item);
  await page.goto('/remote');
  await page.locator('.tabs button').nth(1).click();
  await page.getByRole('button', { name: t('remote_edit'), exact: true }).click();
  const main = page.locator('main');
  const top = () => main.evaluate((el) => el.scrollTop);
  const titles = async () => (await api.state()).service.map((i) => i.title);
  const edge = await main.boundingBox();
  const bottom = edge.y + edge.height;
  const at = await page.locator('.act.handle').evaluateAll((all, y) => {
    const boxes = all.map((el) => el.getBoundingClientRect());
    const i = boxes.findLastIndex((b) => b.y + b.height / 2 < y - 4);
    return { i, x: boxes[i].x + 15, y: boxes[i].y + boxes[i].height / 2 };
  }, bottom);
  expect(at.y).toBeGreaterThan(bottom - 72);

  // Held near the lower edge without moving.
  const before = await titles();
  await page.mouse.move(at.x, at.y);
  await page.mouse.down();
  await page.waitForTimeout(300);
  expect(await top()).toBe(0);
  await page.mouse.up();
  expect(await titles()).toEqual(before);

  // Dragged to the end of the list: it stops there, and the page doesn't grow under it.
  const tall = await main.evaluate((el) => el.scrollHeight);
  await page.mouse.down();
  await page.mouse.move(at.x, at.y - 30, { steps: 3 });
  await page.mouse.move(at.x, bottom - 12, { steps: 5 });
  await expect.poll(async () => (await main.evaluate((el) => el.scrollHeight - el.clientHeight - el.scrollTop)) < 20, { timeout: 15000 }).toBe(true);
  await page.waitForTimeout(200);
  expect(await main.evaluate((el) => el.scrollHeight)).toBeLessThanOrEqual(tall + 2);

  // The console takes that item out: nothing hangs, and the next drag works.
  await api.post(`/api/service/remove/${at.i}`);
  await expect(page.locator('.row.dragged')).toHaveCount(0);
  await page.mouse.up();
  const left = await titles();
  expect(left).toEqual(before.filter((_, i) => i !== at.i));
  await main.evaluate((el) => (el.scrollTop = 0));
  const a = await page.locator('.act.handle').nth(0).boundingBox();
  await page.mouse.move(a.x + 15, a.y + 15);
  await page.mouse.down();
  await page.mouse.move(a.x + 15, a.y + 15 + a.height * 1.5, { steps: 6 });
  await page.mouse.up();
  await expect.poll(async () => (await titles())[1]).toBe(before[0]);
});

test('pulling down loads the page again, with only an icon', async ({ page, api }, ti) => {
  await api.addSongs('Amazing Grace');
  await api.goLive(0);
  await page.goto('/remote');
  await page.waitForSelector('.slide');
  await page.evaluate(() => (window.before = true));
  const cdp = await page.context().newCDPSession(page);
  const touch = (type, y) => cdp.send('Input.dispatchTouchEvent', { type, touchPoints: type === 'touchEnd' ? [] : [{ x: 200, y }] });
  const pull = async (dy) => {
    await touch('touchStart', 150);
    for (let y = 150; y <= 150 + dy; y += 20) await touch('touchMove', y);
  };
  await pull(80);
  await expect(page.locator('.pull')).toHaveCSS('background-color', 'rgba(0, 0, 0, 0)');
  await touch('touchEnd');
  await expect(page.locator('.pull')).toHaveCount(0);
  expect(await page.evaluate(() => window.before)).toBe(true);
  await pull(200);
  await expect(page.locator('.pull.ready')).toHaveCount(1);
  await evidence(page, ti, 'remote-pull');
  await touch('touchEnd');
  await page.waitForFunction(() => !window.before);
  await page.waitForSelector('.slide');
});

test('right after a drag, the bin removes the item it is on', async ({ page, api, t }) => {
  const before = (await api.addSongs('Amazing Grace', 'Велик е Бог')).service;
  await page.goto('/remote');
  await page.locator('.tabs button').nth(1).click();
  await page.getByRole('button', { name: t('remote_edit'), exact: true }).click();
  // The server hasn't answered the move yet.
  let go;
  const wait = new Promise((r) => (go = r));
  await page.route('**/api/service/move', (route) => wait.then(() => route.continue()));
  const handle = await page.locator('.handle').first().boundingBox();
  const [x, y] = [handle.x + handle.width / 2, handle.y + handle.height / 2];
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x, y + 120, { steps: 6 });
  await page.mouse.up();
  await expect(page.locator('.row-title').first()).toHaveText(before[1].title);
  await page.getByRole('button', { name: t('remote_remove') }).first().click();
  await page.getByRole('alertdialog').getByRole('button', { name: t('remote_remove') }).click();
  const st = await api.waitState((s) => s.service.length === 1, 'one removed');
  expect(st.service[0].id).toBe(before[0].id);
  go();
});
