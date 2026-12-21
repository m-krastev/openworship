import { test } from 'node:test';
import assert from 'node:assert/strict';
import { idFromName, outputFromPath, outputLook, outputPath, outputPreset, OUTPUT_PRESETS, parseResolution } from './outputs.js';

test('the projector is plain /display; others /display/<id>', () => {
  assert.equal(outputPath('main'), '/display');
  assert.equal(outputPath(null), '/display');
  assert.equal(outputPath('lobby'), '/display/lobby');
  assert.equal(outputFromPath('/display'), null);
  assert.equal(outputFromPath('/display/'), null);
  assert.equal(outputFromPath('/display/lobby'), 'lobby');
  assert.equal(outputFromPath('/display/lobby/'), 'lobby');
  assert.equal(outputFromPath('/display/Lobby'), null);
  assert.equal(outputFromPath('/display/a/b'), null);
});

test('the projector at its defaults draws exactly as before', () => {
  for (const o of [null, undefined, { id: 'main', name: 'Projector', aspect: 'auto', mode: 'full', background: 'theme', footer: true }]) {
    const l = outputLook(o);
    assert.equal(l.background, null);
    assert.equal(l.pageStyle, '');
    assert.equal(l.frameStyle, '');
    assert.equal(l.lowerThird, null);
    assert.equal(l.footer, true);
    assert.equal(l.transparent, false);
    assert.equal(l.title, null);
  }
});

test('backgrounds, aspect and lower thirds', () => {
  const t = outputLook({ id: 'x', name: 'Stream', background: 'transparent' });
  assert.equal(t.background, 'transparent');
  assert.ok(t.transparent);
  assert.equal(t.title, 'Stream · OpenWorship');
  const c = outputLook({ id: 'x', background: 'color', background_color: '#00b140', aspect: '4:3' });
  assert.equal(c.background, '#00b140');
  assert.equal(c.pageStyle, 'background: #00b140;');
  assert.match(c.frameStyle, /100vh \* 4 \/ 3/);
  // Only colours reach the page's styles.
  assert.equal(outputLook({ background: 'color', background_color: 'red;x' }).background, null);
  const lt = outputLook({ mode: 'lower_third', background: 'theme', lower_third: { pos: 'top', size: 40, lines: 2.4, box: 1, ref: false } });
  assert.ok(lt.transparent, 'a lower third on "theme" is transparent');
  assert.deepEqual(lt.lowerThird, { pos: 'top', align: 'center', size: 25, box: true, ref: false, lines: 2 });
  assert.equal(outputLook({ footer: false }).footer, false);
});

test('resolutions, ids and presets', () => {
  assert.deepEqual(parseResolution('1280 × 720'), [1280, 720]);
  assert.equal(parseResolution('big'), null);
  assert.equal(idFromName('Livestream'), 'livestream');
  assert.equal(idFromName('Hall TV', ['hall-tv']), 'hall-tv-2');
  assert.equal(idFromName('Фоайе'), 'output');
  assert.equal(idFromName('Main'), 'main-2');
  for (const k of OUTPUT_PRESETS) assert.ok(outputPreset(k).mode, k);
  assert.equal(outputPreset('stream').background, 'transparent');
  assert.equal(outputPreset('lobby').slides, false);
});
