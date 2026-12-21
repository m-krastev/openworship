// Planning Center browsing (library panel). Errors carry the server's classification
// (`kind`: not_configured, auth, forbidden, not_found, rate_limited, offline, timeout, server,
// http, bad_response) and, when rate limited, `retryAfter` in seconds.

export class PcoError extends Error {
  constructor(message, kind = 'http', retryAfter = null) {
    super(message);
    this.kind = kind;
    this.retryAfter = retryAfter;
  }
}

async function call(url, opts = {}) {
  let res;
  try {
    res = await fetch(url, {
      headers: { 'Content-Type': 'application/json' },
      ...opts
    });
  } catch (e) {
    // OpenWorship itself isn't answering (the console lost its server).
    throw new PcoError(e.message || 'Network error', 'app_offline');
  }
  if (!res.ok) {
    const text = await res.text().catch(() => '');
    const kind = res.headers.get('x-pco-error') || 'http';
    const ra = parseInt(res.headers.get('retry-after') || '', 10);
    throw new PcoError(text || `HTTP ${res.status}`, kind, Number.isFinite(ra) ? ra : null);
  }
  return res.json();
}

const enc = encodeURIComponent;
const q = (fresh) => (fresh ? '?fresh=1' : '');

export const pco = {
  serviceTypes: (fresh = false) => call(`/api/pco/browse/service-types${q(fresh)}`),
  plans: (st, fresh = false) => call(`/api/pco/browse/service-types/${enc(st)}/plans${q(fresh)}`),
  /** One page of plans: { plans, total, next_offset }. `params`: { range: 'upcoming'|'past',
   *  offset, limit } or { month: 'YYYY-MM' } or { after, before } (YYYY-MM-DD). */
  planPage: (st, params, fresh = false) => {
    const qs = new URLSearchParams();
    for (const [k, v] of Object.entries(params)) if (v !== undefined && v !== null && v !== '') qs.set(k, String(v));
    if (fresh) qs.set('fresh', '1');
    return call(`/api/pco/browse/service-types/${enc(st)}/plans?${qs}`);
  },
  planItems: (st, plan, fresh = false) =>
    call(`/api/pco/browse/service-types/${enc(st)}/plans/${enc(plan)}/items${q(fresh)}`),
  planItem: (service_type_id, plan_id, item_id, use_local = true) =>
    call('/api/pco/browse/item', {
      method: 'POST',
      body: JSON.stringify({ service_type_id, plan_id, item_id, use_local })
    }),
  searchSongs: (query, field = 'title', offset = 0, fresh = false, signal = undefined) =>
    call(
      `/api/pco/songs?q=${enc(query)}&field=${enc(field)}&offset=${offset}${fresh ? '&fresh=1' : ''}`,
      { signal }
    ),
  arrangements: (songId, fresh = false) => call(`/api/pco/songs/${enc(songId)}/arrangements${q(fresh)}`),
  songItem: (songId, arrangement_id = null, use_local = false) =>
    call(`/api/pco/songs/${enc(songId)}/item`, {
      method: 'POST',
      body: JSON.stringify({ arrangement_id, use_local })
    }),
  importSong: (songId, arrangement_id = null) =>
    call(`/api/pco/songs/${enc(songId)}/import`, {
      method: 'POST',
      body: JSON.stringify({ arrangement_id })
    }),
  // Planning Center song -> library song links (openworship_pco_links.json).
  links: () => call('/api/pco/links'),
  link: (pcoSongId, song_id, pco_title = '') =>
    call(`/api/pco/links/${enc(pcoSongId)}`, { method: 'PUT', body: JSON.stringify({ song_id, pco_title }) }),
  linkMany: (links) => call('/api/pco/links', { method: 'POST', body: JSON.stringify({ links }) }),
  unlink: (pcoSongId) => call(`/api/pco/links/${enc(pcoSongId)}`, { method: 'DELETE' })
};

/** Seconds -> "m:ss" (or "h:mm:ss"). */
export function fmtLength(secs) {
  if (!secs) return '';
  const h = Math.floor(secs / 3600);
  const m = Math.floor((secs % 3600) / 60);
  const s = String(secs % 60).padStart(2, '0');
  return h ? `${h}:${String(m).padStart(2, '0')}:${s}` : `${m}:${s}`;
}
