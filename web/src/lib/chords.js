/**
 * Parse a ChordPro line like "[G]Хвалете с [Em]възторг" into segments
 * for rendering chords above lyrics on /stage.
 */
export function parseChordLine(line) {
  const segments = [];
  const regex = /\[([A-GH][A-Za-z0-9#b/+\-°Δ()]*)\]/g;
  let lastIndex = 0;
  let pendingChord = '';
  let match;

  while ((match = regex.exec(line)) !== null) {
    const textBefore = line.slice(lastIndex, match.index);
    if (textBefore.length > 0 || pendingChord) {
      segments.push({ chord: pendingChord, text: textBefore });
    }
    pendingChord = match[1];
    lastIndex = regex.lastIndex;
  }

  const tail = line.slice(lastIndex);
  if (tail.length > 0 || pendingChord) {
    segments.push({ chord: pendingChord, text: tail });
  }
  return segments;
}

export function sectionColor(sectionType) {
  switch (sectionType) {
    case 'verse':
      return '#2563eb';
    case 'chorus':
      return '#d97706';
    case 'bridge':
      return '#7c3aed';
    case 'pre_chorus':
      return '#0891b2';
    case 'bible':
      return '#059669';
    case 'custom':
      return '#4f46e5';
    default:
      return '#475569';
  }
}

// ---------------------------------------------------------------------------
// Transposition (the musicians' chord page). Pitches follow OpenLP's
// transpose_chord; the spelling of the result follows the new key, so a song
// moved to F reads Bb, one moved to E reads G#.

const SHARPS = ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B'];
const FLATS = ['C', 'Db', 'D', 'Eb', 'E', 'F', 'Gb', 'G', 'Ab', 'A', 'Bb', 'B'];
// C and Am use no accidentals: OpenLP's default mix (C#, Eb, F#, Ab, Bb).
const NEUTRAL = ['C', 'C#', 'D', 'Eb', 'E', 'F', 'F#', 'G', 'Ab', 'A', 'Bb', 'B'];
const LETTER = { C: 0, D: 2, E: 4, F: 5, G: 7, A: 9, B: 11, H: 11 };
// Major keys by pitch class: written with flats, with sharps, or neither (C).
const FLAT_MAJOR = new Set([5, 10, 3, 8, 1]); // F Bb Eb Ab Db
const SHARP_MAJOR = new Set([7, 2, 9, 4, 11, 6]); // G D A E B F#

// A note at the start of a chord, of its bass after "/", or after OpenLP's
// "(", "=" or "|" prefixes. "b5" in "Cm7b5" is not at such a place.
const NOTE_RE = /(^|[/(=|])([A-H])(#|b|♯|♭)?/g;
const CHORD_TAG_RE = /\[([^\]\n]*)\]/g;

function pitchOf(letter, accidental, german) {
  let p = LETTER[letter];
  if (german && letter === 'B') p = 10; // German B is English Bb, H is B
  if (accidental === '#' || accidental === '♯') p += 1;
  if (accidental === 'b' || accidental === '♭') p -= 1;
  return (p + 12) % 12;
}

/** Is this the text of an inline [tag] a chord (and not a split marker)? */
export function isChord(tag) {
  return /^[(=|]?[A-H]/.test(tag);
}

/** The first chord of a song stands in for its key: { pitch, minor } or null. */
export function songKey(rawTexts, german = false) {
  for (const raw of rawTexts) {
    for (const m of (raw || '').matchAll(CHORD_TAG_RE)) {
      if (!isChord(m[1])) continue;
      const k = m[1].replace(/^[(=|]/, '').match(/^([A-H])(#|b|♯|♭)?(.*)$/);
      if (!k) continue;
      const rest = k[3];
      const minor = /^(m(?!aj)|mi|-)/.test(rest);
      return { pitch: pitchOf(k[1], k[2], german), minor };
    }
  }
  return null;
}

/** German notation (H for B) if any chord root is an H. */
export function usesGermanNotation(rawTexts) {
  for (const raw of rawTexts) {
    for (const m of (raw || '').matchAll(CHORD_TAG_RE)) {
      if (/(^|[/(=|])H/.test(m[1])) return true;
    }
  }
  return false;
}

function spellingFor(key) {
  if (!key) return NEUTRAL;
  const major = key.minor ? (key.pitch + 3) % 12 : key.pitch;
  if (FLAT_MAJOR.has(major)) return FLATS;
  if (SHARP_MAJOR.has(major)) return SHARPS;
  return NEUTRAL;
}

function spell(pitch, names, german) {
  const n = names[pitch];
  if (!german) return n;
  if (n === 'B') return 'H';
  if (n === 'Bb') return 'B';
  return n;
}

/** Name of a key, e.g. "G", "F#m", for the header. */
export function keyName(key, steps = 0, german = false) {
  if (!key) return '';
  const target = { pitch: (((key.pitch + steps) % 12) + 12) % 12, minor: key.minor };
  return spell(target.pitch, spellingFor(target), german) + (key.minor ? 'm' : '');
}

/**
 * Transpose one chord by `steps` semitones. `key` is the song's original key
 * (from songKey); the result is spelled for the key it moves to.
 */
export function transposeChord(chord, steps, key = null, german = false) {
  const s = ((steps % 12) + 12) % 12;
  if (!s || !chord) return chord;
  const target = key ? { pitch: (key.pitch + s) % 12, minor: key.minor } : null;
  const names = spellingFor(target);
  return chord.replace(NOTE_RE, (_, before, letter, acc) => {
    return before + spell((pitchOf(letter, acc, german) + s) % 12, names, german);
  });
}

/** Transpose every inline [chord] of a slide's raw text; other tags stay. */
export function transposeText(raw, steps, key = null, german = false) {
  if (!raw || !(((steps % 12) + 12) % 12)) return raw || '';
  return raw.replace(CHORD_TAG_RE, (whole, tag) =>
    isChord(tag) ? `[${transposeChord(tag, steps, key, german)}]` : whole
  );
}
