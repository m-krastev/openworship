/** The file's name; one that came inside a service file is named by its hash, so then the title. */
export function mediaLabel(path, title) {
  const name = (path || '').split(/[\\/]/).pop();
  return /^[0-9a-f]{64}(\.|$)/i.test(name) && title ? title : name;
}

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
