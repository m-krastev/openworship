// The console's design system (DESIGN.md) holds: spacing, text sizes, weights, corners, colours and
// icon sizes come from tokens.css. What a slide looks like (the projector, OBS, the stage page) is not
// the console's, and is left out.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const SRC = path.join(import.meta.dirname, '..');
const NOT_CONSOLE = /(SlideCanvas|WebPageLayer|ItemLayer|TickerItem|Display|Obs|Stage)\.svelte$|tokens\.css$/;
/** White under a QR code, black behind a picture. */
const PURE = /^#(fff|ffffff|000|000000)$/i;

const files = fs
  .readdirSync(SRC, { recursive: true })
  .filter((f) => /\.(svelte|css)$/.test(f) && !NOT_CONSOLE.test(f))
  .map((f) => ({ name: f, text: fs.readFileSync(path.join(SRC, f), 'utf8') }));

const styles = ({ name, text }) => (name.endsWith('.css') ? text : [...text.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)].map((m) => m[1]).join('\n')).replace(/\/\*[\s\S]*?\*\//g, '');

/** Every declaration in the console's styles that `wrong(property, value, selector)` says is off. */
function offenders(wrong) {
  const bad = [];
  for (const f of files) {
    for (const [, selector, body] of styles(f).matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
      if (/\.(sg-(stage|text|dual|lines)|words|le-(hit|guide|empty-pic))\b/.test(selector)) continue; // on a slide
      for (const line of body.split(';')) {
        const at = line.indexOf(':');
        if (at < 0) continue;
        const [property, value] = [line.slice(0, at).trim(), line.slice(at + 1).trim()];
        if (wrong(property, value, selector)) bad.push(`${f.name} ${selector.trim()} { ${property}: ${value} }`);
      }
    }
  }
  return bad;
}

test('spacing is a token, never a number', () => {
  assert.deepEqual(offenders((p, v) => /^(padding|margin|gap|row-gap|column-gap)(-|$)/.test(p) && /\d(px|rem)/.test(v)), []);
});

test('text sizes and weights are the scale’s', () => {
  assert.deepEqual(offenders((p, v) => p === 'font-size' && !/^(var\(--text-(xs|md|lg|xl|2xl)\)|inherit|[\d.]+em)$/.test(v)), []);
  assert.deepEqual(offenders((p, v) => p === 'font-weight' && !/^(400|600|inherit)$/.test(v)), []);
});

test('corners are 4, 8, 12 or round', () => {
  assert.deepEqual(offenders((p, v) => p === 'border-radius' && !/^(var\(--r-(sm|md|lg|full)\)|0|50%|inherit)( (var\(--r-(sm|md|lg)\)|0))*$/.test(v)), []);
});

test('colours are tokens', () => {
  assert.deepEqual(offenders((p, v) => (v.match(/#[0-9a-f]{3,8}\b/gi) ?? []).some((c) => !PURE.test(c)) || (/rgba?\(/.test(v) && !/^(text|box)-shadow$/.test(p))), []);
});

test('every second row has the one tint, and no row a coloured bar down one side', () => {
  assert.deepEqual(offenders((p, v, s) => (/nth-(of-type|child)\(even\)/.test(s) && v !== 'var(--row-alt)') || (/^border-(left|right)$/.test(p) && /^([2-9]|\d\d)px/.test(v))), []);
});

test('icons are 16, 20, 24 or 32', () => {
  // Also a size chosen by a condition, in the tag or in a variable called …iconSize.
  const sizes = (f) => [...f.text.matchAll(/<Icon\b[^>]*?\bsize=\{([^}]*)\}/g), ...f.text.matchAll(/\biconSize = (.*);/g)];
  const numbers = (code) => (code.replace(/'[^']*'/g, '').match(/\b\d+\b/g) ?? []).map(Number);
  const bad = files.flatMap((f) => sizes(f).filter((m) => numbers(m[1]).some((n) => ![16, 20, 24, 32].includes(n))).map((m) => `${f.name} ${m[0]}`));
  assert.deepEqual(bad, []);
});

test('every icon asked of lib/icons.js is in it', async () => {
  const icons = await import('./icons.js');
  const bad = files.flatMap((f) => [...f.text.matchAll(/\bicons\.(mdi\w+)/g)].filter((m) => !icons[m[1]]).map((m) => `${f.name} ${m[1]}`));
  assert.deepEqual(bad, []);
});

test('every token used is one there is', () => {
  const tokens = fs.readFileSync(path.join(SRC, 'lib/tokens.css'), 'utf8');
  const known = new Set([...tokens.matchAll(/^\s*(--[\w-]+):/gm)].map((m) => m[1]));
  const bad = files.flatMap((f) => [...f.text.matchAll(/var\((--(?:sp|text|lh|r|h|surface|line|live|warn|ok|accent|sec|shadow|z|t)-[\w-]+)\)/g)].filter((m) => !known.has(m[1])).map((m) => `${f.name} ${m[1]}`));
  assert.deepEqual(bad, []);
});
