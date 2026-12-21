import { test } from 'node:test';
import assert from 'node:assert/strict';
import { PROP_TEMPLATES, propFromTemplate, targetNames } from './props.js';
import { normalizeOverlay } from './layoutItems.js';

test('every template is a valid overlay, as the server stores it', () => {
  for (const kind of PROP_TEMPLATES) {
    const o = propFromTemplate(kind, (k) => `[${k}]`);
    assert.deepEqual(normalizeOverlay(o), o, kind);
    assert.ok(o.name.startsWith('[prop_tpl_'), kind);
    for (const it of o.items) {
      assert.ok(it.x + it.w <= 100 && it.y + it.h <= 100, `${kind} fits the canvas`);
    }
  }
  assert.equal(propFromTemplate('blank').items.length, 0);
});

test('the service countdown counts to a time of day and goes away at zero', () => {
  const o = propFromTemplate('start', (k) => (k === 'prop_start_text' ? 'Starts in {time}' : k));
  assert.equal(o.hide_when_done, true);
  assert.equal(o.items[0].countdown.mode, 'time');
  assert.equal(o.items[0].countdown.at_zero, 'hide');
  assert.equal(o.items[0].text, 'Starts in {time}');
});

test('names are numbered when taken, and ids are new each time', () => {
  const t = (k) => ({ prop_tpl_banner: 'Banner' })[k] ?? k;
  assert.equal(propFromTemplate('banner', t, ['Banner']).name, 'Banner 2');
  assert.equal(propFromTemplate('banner', t, ['Banner', 'Banner 2']).name, 'Banner 3');
  assert.notEqual(propFromTemplate('banner', t).id, propFromTemplate('banner', t).id);
});

test('target names', () => {
  const outputs = [{ id: 'main', name: 'Projector' }, { id: 'lobby', name: 'Lobby' }];
  assert.equal(targetNames([], outputs), null);
  assert.equal(targetNames(undefined, outputs), null);
  assert.deepEqual(targetNames(['lobby'], outputs), ['Lobby']);
  assert.equal(targetNames(['gone'], outputs), null);
});
