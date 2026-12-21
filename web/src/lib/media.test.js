import test from 'node:test';
import assert from 'node:assert/strict';
import {
  AUTO_DEVICE,
  MPV_FILES,
  PDFIUM_FILES,
  bundledMissingText,
  deviceOptions,
  isThisComputer,
  missingDeviceText
} from './media.js';
import { tr } from './i18n.js';

const en = (k) => tr('en', k);
const bg = (k) => tr('bg', k);

const REALTEK = { name: 'wasapi/{0.0.0.00000000}.{a1}', description: 'Speakers (Realtek High Definition Audio)' };
const USB = { name: 'wasapi/{0.0.0.00000000}.{b2}', description: 'Speakers (USB Audio CODEC)' };

test('the system default comes first, then mpv outputs by their description', () => {
  const opts = deviceOptions([{ name: 'auto', description: 'Autoselect device' }, REALTEK, USB], AUTO_DEVICE, '', en);
  assert.deepEqual(
    opts.map((o) => [o.value, o.label, o.missing]),
    [
      ['auto', 'System default', false],
      [REALTEK.name, REALTEK.description, false],
      [USB.name, USB.description, false]
    ]
  );
  assert.equal(opts[0].label, en('audio_device_auto'));
});

test('an output without a description shows its name; duplicates are skipped', () => {
  const opts = deviceOptions([{ name: 'openal' }, { name: '' }, null, REALTEK, REALTEK], AUTO_DEVICE, '', en);
  assert.deepEqual(opts.map((o) => o.label), ['System default', 'openal', REALTEK.description]);
});

test('two outputs with the same description are told apart by name', () => {
  const a = { name: 'wasapi/a', description: 'Speakers' };
  const b = { name: 'wasapi/b', description: 'Speakers' };
  const opts = deviceOptions([a, b], AUTO_DEVICE, '', en);
  assert.deepEqual(opts.slice(1).map((o) => o.label), ['Speakers (wasapi/a)', 'Speakers (wasapi/b)']);
});

test('an unplugged chosen output stays in the list, marked', () => {
  const opts = deviceOptions([REALTEK], USB.name, USB.description, en);
  const last = opts.at(-1);
  assert.equal(last.value, USB.name);
  assert.equal(last.missing, true);
  assert.equal(last.label, 'Speakers (USB Audio CODEC) (not connected)');
  assert.equal(last.description, USB.description);
  assert.equal(deviceOptions([REALTEK], USB.name, '', bg).at(-1).label, `${USB.name} (не е свързан)`);
});

test('before the list is known the chosen output is shown, not marked as unplugged', () => {
  const opts = deviceOptions(null, USB.name, USB.description, en);
  assert.deepEqual(
    opts.map((o) => [o.value, o.label, o.missing]),
    [
      ['auto', 'System default', false],
      [USB.name, USB.description, false]
    ]
  );
  assert.equal(deviceOptions(null, AUTO_DEVICE, '', en).length, 1);
});

test('the unplugged warning names the output', () => {
  assert.equal(missingDeviceText(en, null), '');
  assert.match(missingDeviceText(en, 'Speakers (USB Audio CODEC)'), /Speakers \(USB Audio CODEC\).*not connected.*system default/);
  assert.match(missingDeviceText(bg, 'USB'), /USB.*не е свързан/);
});

test('missing mpv / PDFium messages name the package files', () => {
  const mpv = bundledMissingText(en, 'mpv_missing_help', 'mpv.exe, vulkan-1.dll', MPV_FILES);
  assert.match(mpv, /openworship\.exe/);
  assert.match(mpv, /mpv\.exe, vulkan-1\.dll/);
  assert.match(mpv, /[Vv]ideo/);
  assert.ok(!mpv.includes('{files}'));
  assert.match(bundledMissingText(en, 'mpv_missing_help', '', MPV_FILES), /mpv\.exe, vulkan-1\.dll/, 'Windows names by default');
  const pdf = bundledMissingText(bg, 'pres_pdf_missing_help', 'pdfium.dll', PDFIUM_FILES);
  assert.match(pdf, /pdfium\.dll/);
  assert.match(pdf, /PDF/);
  assert.match(bundledMissingText(en, 'pres_pdf_missing_help', undefined, PDFIUM_FILES), /pdfium\.dll/);
});

test('every media string exists in English and Bulgarian, with the same placeholders', async () => {
  const { MEDIA_STRINGS } = await import('./i18n_media.js');
  assert.deepEqual(Object.keys(MEDIA_STRINGS.bg).sort(), Object.keys(MEDIA_STRINGS.en).sort());
  for (const key of Object.keys(MEDIA_STRINGS.en)) {
    const holes = (s) => (s.match(/\{\w+\}/g) || []).sort();
    assert.deepEqual(holes(MEDIA_STRINGS.bg[key]), holes(MEDIA_STRINGS.en[key]), key);
    assert.equal(tr('bg', key), MEDIA_STRINGS.bg[key], `${key} is registered in i18n.js`);
  }
});

test('the old download strings are gone', () => {
  for (const key of ['mpv_download', 'mpv_downloading', 'mpv_download_hint', 'pres_pdf_download', 'pres_pdf_downloading']) {
    assert.equal(tr('en', key), key, key);
  }
});

test('only the computer running OpenWorship chooses its audio output', () => {
  for (const h of ['127.0.0.1', 'localhost', '[::1]']) assert.ok(isThisComputer(h), h);
  for (const h of ['192.168.88.20', 'church-pc.local', '']) assert.ok(!isThisComputer(h), h);
});
