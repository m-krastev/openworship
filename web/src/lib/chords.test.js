// Run with: (cd web && npm test)
import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import {
  transposeChord,
  transposeText,
  songKey,
  keyName,
  usesGermanNotation,
  parseChordLine
} from './chords.js';

const G = { pitch: 7, minor: false };

describe('transposeChord', () => {
  it('leaves the chord alone at 0 steps', () => {
    assert.equal(transposeChord('Bbsus4', 0, G), 'Bbsus4');
    assert.equal(transposeChord('A/C#', 12, G), 'A/C#');
  });

  it('moves the root and the bass, keeping the quality', () => {
    assert.equal(transposeChord('G', 2, G), 'A');
    assert.equal(transposeChord('Em7', 2, G), 'F#m7');
    assert.equal(transposeChord('D/F#', 2, G), 'E/G#');
    assert.equal(transposeChord('Am/G', 2, G), 'Bm/A');
    assert.equal(transposeChord('Cm7b5', 2, G), 'Dm7b5');
    assert.equal(transposeChord('Gsus', -2, G), 'Fsus');
  });

  it('spells for the new key: flats in F, sharps in E', () => {
    // G -> F (down 2): C -> Bb, not A#
    assert.equal(transposeChord('C', -2, G), 'Bb');
    // G -> E (down 3): B -> G#, not Ab
    assert.equal(transposeChord('B', -3, G), 'G#');
    // minor key: Em -> Dm reads flats (Dm is relative of F)
    assert.equal(transposeChord('C', -2, { pitch: 4, minor: true }), 'Bb');
  });

  it('wraps around the octave in both directions', () => {
    assert.equal(transposeChord('B', 1, G), 'C');
    assert.equal(transposeChord('C', -1, G), 'B');
    assert.equal(transposeChord('A', 14, G), 'B');
  });

  it('keeps OpenLP prefixes', () => {
    assert.equal(transposeChord('(G)', 2, G), '(A)');
    assert.equal(transposeChord('=D', 2, G), '=E');
  });

  it('reads and writes German notation (H = B, B = Bb)', () => {
    const key = { pitch: 7, minor: false };
    assert.equal(transposeChord('H7', 1, key, true), 'C7');
    assert.equal(transposeChord('C', -2, key, true), 'B');
    assert.equal(transposeChord('A', 2, key, true), 'H');
  });
});

describe('transposeText', () => {
  it('changes only the chords of a line', () => {
    assert.equal(transposeText('[G]Хвалете с [Em]възторг', 2, G), '[A]Хвалете с [F#m]възторг');
  });
  it('leaves split markers and plain text', () => {
    assert.equal(transposeText('a [---] b [--}{--]', 3, G), 'a [---] b [--}{--]');
    assert.equal(transposeText('no chords', 5, G), 'no chords');
  });
  it('is the identity at 0 steps', () => {
    assert.equal(transposeText('[Bb]x', 0, G), '[Bb]x');
  });
});

describe('song key', () => {
  it('takes the first chord of the song', () => {
    assert.deepEqual(songKey(['no chords here', '[Em]a [C]b']), { pitch: 4, minor: true });
    assert.deepEqual(songKey(['[Cmaj7]x']), { pitch: 0, minor: false });
    assert.equal(songKey(['plain']), null);
  });
  it('names the key after a move', () => {
    assert.equal(keyName(G, 0), 'G');
    assert.equal(keyName(G, -2), 'F');
    assert.equal(keyName(G, 3), 'Bb');
    assert.equal(keyName({ pitch: 4, minor: true }, 2), 'F#m');
    assert.equal(keyName(G, 4, true), 'H');
  });
  it('detects German notation by an H chord', () => {
    assert.equal(usesGermanNotation(['[G]a [H7]b']), true);
    assert.equal(usesGermanNotation(['[G]a [B7]b [A/H]']), true);
    assert.equal(usesGermanNotation(['[G]a [Bb]b Hallelujah']), false);
  });
});

describe('parseChordLine', () => {
  it('puts each chord over the text after it', () => {
    assert.deepEqual(parseChordLine('[G]Хва[Em]лете'), [
      { chord: 'G', text: 'Хва' },
      { chord: 'Em', text: 'лете' }
    ]);
  });
});
