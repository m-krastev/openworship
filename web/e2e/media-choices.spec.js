// "Audio only" and "Loop" from the Media tab go with the item, whichever way it gets to Live, and
// can be changed in the service. (What mpv is told on every way: src/mpv_tests.rs.)
import { test, expect, openConsole, clippedIn, dataDir, evidence, pickFile } from './helpers.js';
import fs from 'node:fs';
import path from 'node:path';

/** A minute of silence. Not one of the music endings: a video for OpenWorship. */
function film(name) {
  const n = 8000 * 60;
  const b = Buffer.alloc(44 + n, 0x80);
  b.write('RIFF', 0); b.writeUInt32LE(36 + n, 4); b.write('WAVEfmt ', 8);
  b.writeUInt32LE(16, 16); b.writeUInt16LE(1, 20); b.writeUInt16LE(1, 22);
  b.writeUInt32LE(8000, 24); b.writeUInt32LE(8000, 28); b.writeUInt16LE(1, 32); b.writeUInt16LE(8, 34);
  b.write('data', 36); b.writeUInt32LE(n, 40);
  const file = path.join(dataDir(), '..', name);
  fs.writeFileSync(file, b);
  return file;
}

const emptyLibrary = async (api) => api.post('/api/media/delete', { ids: (await api.get('/api/media')).items.map((i) => i.id) });

test.beforeEach(async ({ api }) => {
  const ok = await api.post('/api/mpv/play', { path: film('probe.mp4'), audio_only: true }).then(() => true, () => false);
  test.skip(!ok, 'no mpv');
  await api.post('/api/mpv/stop');
  await emptyLibrary(api);
});
test.afterEach(async ({ api }) => {
  await api.post('/api/mpv/stop').catch(() => {});
  await emptyLibrary(api);
});

const heard = { audio_only: true, loop: true };
const name = 'Песен за начало.mp4';

for (const layout of ['classic', 'show']) {
  test.describe(layout, () => {
    test.use({ layout });
    test('audio only and loop go with the item everywhere', async ({ page, api, lang, t }, info) => {
      const file = film(name);
      await api.post('/api/media/add', { paths: [file] });
      await openConsole(page, lang);
      await page.getByTitle(t('media_tab'), { exact: true }).first().click();
      const row = page.locator('.library-panel .lib-row', { hasText: name });
      const rows = page.locator('.service-panel .service-item-row');
      const marks = (where) => where.locator('.media-mark');
      const both = async (where) => {
        await expect(marks(where)).toHaveCount(2);
        await expect(marks(where).nth(0)).toHaveAttribute('title', t('media_audio_only'));
        await expect(marks(where).nth(1)).toHaveAttribute('title', t('media_loop'));
      };
      const live = page.locator('.live-panel .deck-head');
      const isHeard = async (way) => {
        const st = await api.waitState((x) => x.mpv.playing && x.mpv.file === file, way);
        expect([way, st.mpv.audio_only, st.mpv.loop_file, st.layers.slide.item.play]).toEqual([way, true, true, heard]);
        await both(live);
        await api.post('/api/mpv/stop');
        await api.post('/api/layers/clear/all');
        await expect(marks(live)).toHaveCount(0);
      };
      await row.click();
      await page.getByLabel(t('media_audio_only'), { exact: true }).check();
      await page.getByLabel(t('media_loop'), { exact: true }).check();

      // Preview, and from there to Live.
      await page.locator('.library-panel').getByRole('button', { name: t('preview'), exact: true }).last().click();
      await api.waitState((x) => x.preview.item?.play?.audio_only, 'preview');
      const preview = page.locator(layout === 'show' ? '.show-preview' : '.preview-head');
      await both(preview);
      await page.locator(layout === 'show' ? '.show-preview .sg-card' : '.deck-panel:not(.live-panel) .slide-card').dblclick();
      await isHeard('preview');

      // Dragged to Live and to the service, and "Add to service".
      await row.dragTo(live);
      await isHeard('dragged');
      await row.dragTo(page.locator('.service-panel .compact-list'));
      await expect(rows).toHaveCount(1);
      await page.getByRole('button', { name: `+ ${t('add_to_service')}` }).click();
      await expect(rows).toHaveCount(2);
      for (const i of [0, 1]) await both(rows.nth(i));
      await rows.nth(0).dblclick();
      await api.waitState((x) => x.mpv.playing, 'service');
      await evidence(page, info, `media-choices-${layout}`);
      expect(await clippedIn(page, '.service-panel')).toEqual([]);
      expect(await clippedIn(page, '.live-panel')).toEqual([]);
      await isHeard('service');

      if (layout === 'show') {
        await page.locator('.show-block[data-row="1"] .sg-card').click();
        return isHeard('card');
      }

      // Changed in the service: there is a tick, Undo takes it back.
      const choose = async (key, was) => {
        await rows.nth(1).click({ button: 'right' });
        const entry = page.locator('.ow-menu').getByRole('menuitemcheckbox', { name: t(key), exact: true });
        await expect(entry).toHaveAttribute('aria-checked', String(was));
        if (key === 'media_loop') await evidence(page, info, 'media-choices-menu');
        await entry.click();
      };
      await choose('media_loop', true);
      await expect(marks(rows.nth(1))).toHaveCount(1);
      await choose('media_audio_only', true);
      await expect(marks(rows.nth(1))).toHaveCount(0);
      await rows.nth(1).dblclick();
      const seen = await api.waitState((x) => x.mpv.playing, 'as a video');
      expect([seen.mpv.audio_only, seen.mpv.loop_file]).toEqual([false, false]);
      // While its picture is on the projector: it goes, and the sound plays on.
      await choose('media_audio_only', false);
      await api.waitState((x) => x.mpv.playing && x.mpv.audio_only, 'only heard now');
      await expect(marks(live)).toHaveCount(1);
      await page.locator('.service-panel').getByRole('button', { name: t('service_undo'), exact: true }).click();
      await api.waitState((x) => x.mpv.playing && !x.mpv.audio_only, 'undone');
      await expect(marks(live)).toHaveCount(0);
      await api.post('/api/mpv/stop');
      await api.post('/api/layers/clear/all');

      // Saved and opened again.
      page.on('dialog', (d) => d.accept());
      const [download] = await Promise.all([page.waitForEvent('download'), page.keyboard.press('Control+S')]);
      const saved = info.outputPath('service.osz');
      await download.saveAs(saved);
      await api.post('/api/service/clear');
      await expect(rows).toHaveCount(0);
      pickFile(saved);
      await page.keyboard.press('Control+O');
      await expect(rows).toHaveCount(2);
      await both(rows.nth(0));
      await expect(marks(rows.nth(1))).toHaveCount(0);
    });
  });
}
