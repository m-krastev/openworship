// Song Maintenance (authors / topics / song books) and Find Duplicate Songs endpoints.
async function req(url, opts = {}) {
  const res = await fetch(url, {
    headers: { 'Content-Type': 'application/json' },
    ...opts
  });
  if (!res.ok) {
    const msg = await res.text().catch(() => res.statusText);
    throw new Error(msg || `HTTP ${res.status}`);
  }
  const ct = res.headers.get('content-type') || '';
  return ct.includes('application/json') ? res.json() : res.text();
}

export const maint = {
  /** { authors: [{id, first_name, last_name, display_name, songs}], topics: [{id, name, songs}], books: [{id, name, publisher, songs}] } */
  lists: () => req('/api/songs/maintenance'),
  /** kind: 'authors' | 'topics' | 'books' */
  songsUsing: (kind, id) => req(`/api/songs/maintenance/${kind}/${id}/songs`),
  add: (kind, entry) => req(`/api/songs/maintenance/${kind}`, { method: 'POST', body: JSON.stringify(entry) }),
  update: (kind, id, entry, merge = false) =>
    req(`/api/songs/maintenance/${kind}/${id}${merge ? '?merge=true' : ''}`, { method: 'PUT', body: JSON.stringify(entry) }),
  remove: (kind, id) => req(`/api/songs/maintenance/${kind}/${id}`, { method: 'DELETE' }),

  duplicatesStatus: () => req('/api/songs/duplicates'),
  duplicatesStart: () => req('/api/songs/duplicates/start', { method: 'POST' }),
  duplicatesCancel: () => req('/api/songs/duplicates/cancel', { method: 'POST' }),
  reviewSong: (id) => req(`/api/songs/review/${id}`),
  deleteSong: (id) => req(`/api/songs/${id}`, { method: 'DELETE' })
};
