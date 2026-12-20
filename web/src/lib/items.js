/** A service item for a media file: it plays in mpv when it goes live. */
export function mediaItem(path) {
  const clean = path.trim();
  const name = clean.split(/[\\/]/).pop();
  return {
    id: crypto.randomUUID(),
    kind: 'media',
    title: name,
    subtitle: clean,
    slides: [
      { id: `media-${crypto.randomUUID()}`, tag: '▶', openlp_key: null, section_type: 'other', text: '', raw_text: '', footer: null, verse_ref: null, bible_meta: null }
    ],
    notes: '',
    theme_name: null,
    source_id: null,
    authors: null,
    copyright: null,
    ccli_number: null,
    media_path: clean,
    macro_id: null
  };
}
