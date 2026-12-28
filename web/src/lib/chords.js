// ---------------------------------------------------------------------------
// What a chord is. One grammar for showing and transposing, after OpenLP's
// render.py (_construct_chord_regex): optional "=", "(" or "|" prefixes, a
// note, then only known suffix words, and an optional "/" bass. So [Chorus],
// [Hold] or [Amen] stay text, as in OpenLP, and C(Add9) keeps its "Add".
// OpenLP's suffixes, plus ♯/♭, capitalised words (Add, Sus), ° ø Δ, "mi", 6/9 and m/maj7.
// The server takes the same ones out of the projector's words (is_chord_token in src/xml.rs);
// chords.cases.json tests both.

const SUFFIX = '(?:maj|Maj|MAJ|min|Min|sus|Sus|SUS|dim|Dim|add|Add|ADD|aug|Aug|dom|Dom|omit|no|mi|/[0-9]|/maj|/Maj|[0-9]|[b#♯♭x+\\-Mm()°øΔ])*';
const NOTE = '(?:Do|Re|Mi|Fa|Sol|La|Si|[A-H])(?:#|b|♯|♭)?';
const CHORD_SRC = `([(=|]*)(?:(${NOTE})(${SUFFIX})(?:/(${NOTE})(${SUFFIX}))?|(N\\.C\\.)\\)*)`;
const CHORD_RE = new RegExp(`^\\s*${CHORD_SRC}\\s*$`);

/**
 * The parts of a chord tag's text, or null if it is not a chord:
 * { prefix, root, quality, bass, bassQuality } (bass '' when there is none),
 * or { prefix, nc: true } for N.C. ("no chord").
 */
export function parseChord(tag) {
  const m = CHORD_RE.exec(tag || '');
  if (!m) return null;
  if (m[6]) return { prefix: m[1], nc: true };
  return { prefix: m[1], root: m[2], quality: m[3], bass: m[4] || '', bassQuality: m[5] || '' };
}

/** Is this the text of an inline [tag] a chord (and not [Chorus] or a split marker)? */
export function isChord(tag) {
  return CHORD_RE.test(tag || '');
}

const TAG_RE = /\[([^\]\n]*)\]/g;

/**
 * Parse a ChordPro line like "[G]Хвалете с [Em]възторг" into segments
 * for rendering chords above lyrics on /stage. Tags that are not chords
 * ([Chorus], [x2]) stay in the text.
 */
export function parseChordLine(line) {
  const segments = [];
  let lastIndex = 0;
  let pendingChord = '';
  let text = '';
  for (const m of line.matchAll(TAG_RE)) {
    if (!isChord(m[1])) continue;
    text = line.slice(lastIndex, m.index);
    if (text.length > 0 || pendingChord) segments.push({ chord: pendingChord, text });
    pendingChord = m[1];
    lastIndex = m.index + m[0].length;
  }
  const tail = line.slice(lastIndex);
  if (tail.length > 0 || pendingChord) segments.push({ chord: pendingChord, text: tail });
  return segments;
}

/** The UI kit's tone for a slide's section (Chip tones, --sec-* in tokens.css). */
export function sectionTone(sectionType) {
  switch (sectionType) {
    case 'verse':
    case 'chorus':
    case 'bridge':
      return sectionType;
    case 'pre_chorus':
      return 'pre';
    default:
      return 'other';
  }
}

export function sectionColor(sectionType) {
  return `var(--sec-${sectionTone(sectionType)})`;
}

// ---------------------------------------------------------------------------
// Transposition (the musicians' chord page). Pitches follow OpenLP's
// transpose_chord; the spelling of the result follows the new key, so a song
// moved to F reads Bb, one moved to E reads G#.

const SHARPS = ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B'];
const FLATS = ['C', 'Db', 'D', 'Eb', 'E', 'F', 'Gb', 'G', 'Ab', 'A', 'Bb', 'B'];
// C and Am use no accidentals: OpenLP's default mix (C#, Eb, F#, Ab, Bb).
const NEUTRAL = ['C', 'C#', 'D', 'Eb', 'E', 'F', 'F#', 'G', 'Ab', 'A', 'Bb', 'B'];
const NEO_SHARPS = ['Do', 'Do#', 'Re', 'Re#', 'Mi', 'Fa', 'Fa#', 'Sol', 'Sol#', 'La', 'La#', 'Si'];
const NEO_FLATS = ['Do', 'Reb', 'Re', 'Mib', 'Mi', 'Fa', 'Solb', 'Sol', 'Lab', 'La', 'Sib', 'Si'];
const NEO_NEUTRAL = ['Do', 'Do#', 'Re', 'Mib', 'Mi', 'Fa', 'Fa#', 'Sol', 'Lab', 'La', 'Sib', 'Si'];
const LETTER = {
  C: 0, D: 2, E: 4, F: 5, G: 7, A: 9, B: 11, H: 11,
  Do: 0, Re: 2, Mi: 4, Fa: 5, Sol: 7, La: 9, Si: 11
};
// Major keys by pitch class: written with flats, with sharps, or neither (C).
const FLAT_MAJOR = new Set([5, 10, 3, 8, 1]); // F Bb Eb Ab Db
const SHARP_MAJOR = new Set([7, 2, 9, 4, 11, 6]); // G D A E B F#

function normNotation(notation) {
  if (notation === true || notation === 'german') return 'german';
  if (notation === 'neo_latin') return 'neo_latin';
  return 'english';
}

function pitchOf(note, notation) {
  const german = normNotation(notation) === 'german';
  const m = /^(Do|Re|Mi|Fa|Sol|La|Si|[A-H])(.*)$/.exec(note || '');
  if (!m) return 0;
  const letter = m[1];
  const accidental = m[2];
  let p = LETTER[letter];
  if (german && letter === 'B') p = 10; // German B is English Bb, H is B
  if (accidental === '#' || accidental === '♯') p += 1;
  if (accidental === 'b' || accidental === '♭') p -= 1;
  return (p + 12) % 12;
}

/** The chords of a song's slides, parsed, in order. */
function* chordsOf(rawTexts) {
  for (const raw of rawTexts) {
    for (const m of (raw || '').matchAll(TAG_RE)) {
      const c = parseChord(m[1]);
      if (c && !c.nc) yield c;
    }
  }
}

/** The first chord of a song stands in for its key: { pitch, minor } or null. */
export function songKey(rawTexts, notation = false) {
  for (const c of chordsOf(rawTexts)) {
    const minor = /^(m(?!aj)|mi|-)/.test(c.quality);
    return { pitch: pitchOf(c.root, notation), minor };
  }
  return null;
}

/** German notation (H for B) if any chord's root or bass is an H. */
export function usesGermanNotation(rawTexts) {
  for (const c of chordsOf(rawTexts)) {
    if (c.root[0] === 'H' || c.bass[0] === 'H') return true;
  }
  return false;
}

function spellingFor(key, neoLatin = false) {
  if (!key) return neoLatin ? NEO_NEUTRAL : NEUTRAL;
  const major = key.minor ? (key.pitch + 3) % 12 : key.pitch;
  if (FLAT_MAJOR.has(major)) return neoLatin ? NEO_FLATS : FLATS;
  if (SHARP_MAJOR.has(major)) return neoLatin ? NEO_SHARPS : SHARPS;
  return neoLatin ? NEO_NEUTRAL : NEUTRAL;
}

function spell(pitch, names, notation) {
  const mode = normNotation(notation);
  const n = names[pitch];
  if (mode === 'neo_latin') return n;
  if (mode !== 'german') return n;
  if (n === 'B') return 'H';
  if (n === 'Bb') return 'B';
  return n;
}

/** Name of a key, e.g. "G", "F#m", "Sol", for the header. */
export function keyName(key, steps = 0, notation = false) {
  if (!key) return '';
  const mode = normNotation(notation);
  const target = { pitch: (((key.pitch + steps) % 12) + 12) % 12, minor: key.minor };
  return spell(target.pitch, spellingFor(target, mode === 'neo_latin'), mode) + (key.minor ? 'm' : '');
}

/**
 * Transpose one chord by `steps` semitones. `key` is the song's original key
 * (from songKey); the result is spelled for the key it moves to.
 */
export function transposeChord(chord, steps, key = null, notation = false) {
  const mode = normNotation(notation);
  const s = ((steps % 12) + 12) % 12;
  if ((!s && mode !== 'neo_latin') || !chord) return chord;
  const c = parseChord(chord);
  if (!c || c.nc) return chord;
  const target = key ? { pitch: (key.pitch + s) % 12, minor: key.minor } : null;
  const names = spellingFor(target, mode === 'neo_latin');
  const move = (note) => spell((pitchOf(note, mode) + s) % 12, names, mode);
  return c.prefix + move(c.root) + c.quality + (c.bass ? '/' + move(c.bass) + c.bassQuality : '');
}

/** Transpose every inline [chord] of a slide's raw text; other tags stay. */
export function transposeText(raw, steps, key = null, notation = false) {
  const mode = normNotation(notation);
  if (!raw || (!(((steps % 12) + 12) % 12) && mode !== 'neo_latin')) return raw || '';
  return raw.replace(TAG_RE, (whole, tag) =>
    isChord(tag) ? `[${transposeChord(tag, steps, key, mode)}]` : whole
  );
}
