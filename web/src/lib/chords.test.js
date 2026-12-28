// Run with: (cd web && npm test)
import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  transposeChord,
  transposeText,
  songKey,
  keyName,
  usesGermanNotation,
  parseChordLine,
  parseChord,
  isChord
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

describe('what a chord is (OpenLP grammar)', () => {
  it('accepts normal chords, slash chords and qualities', () => {
    for (const c of ['G', 'Em', 'D/F#', 'Am/G', 'Csus4', 'Gsus', 'Cadd9', 'Cmaj7', 'CMaj7', 'CM7', 'Cdim7', 'C°7', 'Cø', 'Caug', 'C+', 'Am7b5', 'C#m7', 'Bb', 'A#', 'Ebm', 'Em9(no3)', 'A2/C#', 'N.C.'])
      assert.equal(isChord(c), true, c);
  });
  it('accepts OpenLP prefixes and ♯/♭', () => {
    for (const c of ['=E', '(A)', '|G', '(=D)', 'F♯m', 'B♭', 'E♭/G']) assert.equal(isChord(c), true, c);
  });
  it('does not take words for chords', () => {
    for (const w of ['Chorus', 'Hold', 'Amen', 'Bridge', 'Coda', 'Fine', 'Ending', 'Add', 'Dad', 'x2', '---', '--}{--', 'G F', ''])
      assert.equal(isChord(w), false, w);
  });
  it('splits root, quality and bass', () => {
    assert.deepEqual(parseChord('(F♯m7/C#)'), { prefix: '(', root: 'F♯', quality: 'm7', bass: 'C#', bassQuality: ')' });
    assert.deepEqual(parseChord('N.C.'), { prefix: '', nc: true });
    assert.equal(parseChord('Chorus'), null);
  });
});

describe('audit cases (round 4)', () => {
  it('shows [=E], [(A)] and [F♯m] as chords, not text', () => {
    assert.deepEqual(parseChordLine('[=E]a [(A)]b [F♯m]c'), [
      { chord: '=E', text: 'a ' },
      { chord: '(A)', text: 'b ' },
      { chord: 'F♯m', text: 'c' }
    ]);
  });
  it('leaves [Chorus] and [Hold] as text and untransposed', () => {
    assert.equal(transposeText('[Chorus] [G]a', 2, G), '[Chorus] [A]a');
    assert.deepEqual(parseChordLine('[Chorus] [G]a'), [
      { chord: '', text: '[Chorus] ' },
      { chord: 'G', text: 'a' }
    ]);
    assert.equal(transposeText('[Hold] [C]a', 2, G), '[Hold] [D]a');
  });
  it('a word in brackets does not switch the song to German notation', () => {
    assert.equal(usesGermanNotation(['[Hold] [G]a [B]b']), false);
    // so an English B stays B (+1 is C), not German B = Bb (+1 would be B)
    assert.equal(transposeText('[Hold] [B]b', 1, G, usesGermanNotation(['[Hold] [B]b'])), '[Hold] [C]b');
  });
  it('C(Add9) keeps its Add', () => {
    assert.equal(transposeChord('C(Add9)', 2, G), 'D(Add9)');
    assert.equal(transposeChord('C(add9)/E', 2, G), 'D(add9)/F#');
  });
  it('transposes ♯/♭ and prefixes', () => {
    assert.equal(transposeChord('F♯m', 2, G), 'G#m');
    assert.equal(transposeChord('B♭', 2, { pitch: 5, minor: false }), 'C');
    assert.equal(transposeChord('(A)', 2, G), '(B)');
    assert.equal(transposeChord('|G', 2, G), '|A');
    assert.equal(transposeChord('N.C.', 2, G), 'N.C.');
  });
  it('Bb and A# are the same pitch, spelled for the new key', () => {
    assert.equal(transposeChord('Bb', 2, G), transposeChord('A#', 2, G));
    assert.equal(transposeChord('A#', 0, G), 'A#');
    // into F (flats): A# + 1 = B, Bb - 2 = Ab
    assert.equal(transposeChord('Bb', -2, G), 'Ab');
    assert.equal(transposeChord('A#', -2, G), 'Ab');
  });
  it('keeps sus/add/maj7/dim and transposes only root and bass', () => {
    assert.equal(transposeChord('Dsus2', 2, G), 'Esus2');
    assert.equal(transposeChord('Gmaj7', -2, G), 'Fmaj7');
    assert.equal(transposeChord('Bdim7', 1, G), 'Cdim7');
    assert.equal(transposeChord('Cadd9', 2, G), 'Dadd9');
    assert.equal(transposeChord('Am7b5', 2, G), 'Bm7b5');
  });
  it('a German-notation song', () => {
    const raw = ['[D]Ich [H]bin [Hm7]da [B]hier [G/H]x'];
    const german = usesGermanNotation(raw);
    assert.equal(german, true);
    const key = songKey(raw, german);
    assert.deepEqual(key, { pitch: 2, minor: false });
    // D -> E: H -> C#, B (= Bb) -> C, G/H -> A/C#
    assert.equal(transposeText(raw[0], 2, key, german), '[E]Ich [C#]bin [C#m7]da [C]hier [A/C#]x');
    // D -> C: H -> A, B -> As (spelled Ab), C has H for B
    assert.equal(transposeText('[D]a [E]b', -2, key, german), '[C]a [D]b');
    assert.equal(transposeChord('C', -1, key, german), 'H');
  });
  it('the key skips non-chord tags', () => {
    assert.deepEqual(songKey(['[Chorus]', '[Hold] [Am]x']), { pitch: 9, minor: true });
  });
  it('supports explicit German and Neo-Latin chord notation', () => {
    // Explicit German in F major (no H present in text, so auto-detect couldn't know)
    const fKey = songKey(['[F]a [B]b [C]c'], 'german');
    assert.deepEqual(fKey, { pitch: 5, minor: false });
    assert.equal(transposeText('[F]a [B]b [C]c', 2, fKey, 'german'), '[G]a [C]b [D]c');
    // Neo-Latin displays Do-Re-Mi even at 0 steps, and parseChordLine recognizes it
    const cKey = songKey(['[C]Grace [G]and [Em]peace'], 'neo_latin');
    const converted = transposeText('[C]Grace [G]and [Em]peace', 0, cKey, 'neo_latin');
    assert.equal(converted, '[Do]Grace [Sol]and [Mim]peace');
    assert.equal(keyName(cKey, 2, 'neo_latin'), 'Re');
    const segs = parseChordLine(converted);
    assert.deepEqual(segs, [
      { chord: 'Do', text: 'Grace ' },
      { chord: 'Sol', text: 'and ' },
      { chord: 'Mim', text: 'peace' }
    ]);
  });
});

it('the same tags are chords here and in the server (src/xml.rs)', () => {
  const cases = JSON.parse(readFileSync(new URL('./chords.cases.json', import.meta.url), 'utf8'));
  for (const c of cases.chords) assert.equal(isChord(c), true, c);
  for (const w of cases.words) assert.equal(isChord(w), false, w);
});
