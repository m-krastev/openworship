// Planning Center song links: what the panel shows for a Planning Center song and what
// "Link all suggestions" links. A song here is the server's PcoSongInfo
// ({ id, title, link: {song_id, title, songbook, broken} | null, suggestions: [...] }).

/** 'linked' | 'broken' | 'suggested' (a strong suggestion) | 'possible' | 'none' */
export function linkState(song) {
  if (!song) return 'none';
  if (song.link) return song.link.broken ? 'broken' : 'linked';
  const top = song.suggestions?.[0];
  if (!top) return 'none';
  return top.strong ? 'suggested' : 'possible';
}

/** "79-mrazen-i-syden (Песни 79)" */
export function songLabel(s) {
  if (!s) return '';
  return s.songbook ? `${s.title} (${s.songbook})` : s.title;
}

/**
 * The links "Link all suggestions" makes: every song that isn't linked (or whose link is
 * broken) and has a strong first suggestion, once per Planning Center song.
 */
export function bulkLinks(songs) {
  const seen = new Set();
  const out = [];
  for (const s of songs) {
    if (!s || seen.has(s.id)) continue;
    const st = linkState(s);
    const top = s.suggestions?.[0];
    if ((st === 'suggested' || (st === 'broken' && top?.strong)) && top) {
      seen.add(s.id);
      out.push({ pco_song_id: s.id, song_id: top.song_id, pco_title: s.title });
    }
  }
  return out;
}

/** The same Planning Center song with a new link (or none), without changing anything else. */
export function withLink(song, pcoSongId, link) {
  if (!song || song.id !== pcoSongId) return song;
  return { ...song, link };
}

/** A query for the library picker: the songbook number of "79.MРАЗЕН И СЪДЕН", else the title. */
export function pickerQuery(title) {
  const m = /^\s*(\d{1,4})\s*[.)\-:]/.exec(title || '') || /^\s*(\d{1,4})\s*$/.exec(title || '');
  return m ? m[1] : (title || '').trim();
}
