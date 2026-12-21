// Team notes on slides ("band repeats the chorus twice"): shown in the console's Preview and
// Live lists and slide grids and on /stage, never on /display or /obs. The server keeps them in
// openworship_slide_notes.json and sends them in every snapshot as
// `team_notes: { preview: {idx: note}, live: {idx: note}, service: [{idx: note}, ...] }`.

/** Same limit as the server (src/db/slide_notes.rs MAX_CHARS). */
export const MAX_NOTE_CHARS = 200;

/** The notes (slide index -> note) of the item in one place. */
export function notesAt(teamNotes, where, serviceIndex = null) {
  if (!teamNotes) return {};
  if (where === 'service') return teamNotes.service?.[serviceIndex] ?? {};
  return teamNotes[where] ?? {};
}

/** One slide's note, or ''. */
export function noteOf(notes, idx) {
  return (notes && notes[idx]) || '';
}

/**
 * Where a slide's note is kept, as the server decides it (src/db/slide_notes.rs key_for):
 * 'song' (that verse of the song, in every arrangement), 'custom' (that custom slide) or
 * 'item' (only this service item; saved with the service).
 */
export function noteScope(item, idx) {
  const slide = item?.slides?.[idx];
  if (!slide) return null;
  if (item.kind === 'song' && item.source_id != null && (slide.openlp_key || '').trim()) return 'song';
  if (item.kind === 'custom' && item.source_id != null) return 'custom';
  return 'item';
}

/** A note as the server stores it: one line, spaces collapsed, at most MAX_NOTE_CHARS. */
export function cleanNote(raw) {
  const one = String(raw ?? '').split(/\s+/).filter(Boolean).join(' ');
  return [...one].slice(0, MAX_NOTE_CHARS).join('').trimEnd();
}
