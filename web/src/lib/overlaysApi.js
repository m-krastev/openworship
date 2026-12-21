// Overlays and slide items (src/overlays_api.rs).
import { goToLogin } from './auth.js';

async function req(url, opts = {}) {
  const res = await fetch(url, { headers: { 'Content-Type': 'application/json' }, ...opts });
  if (!res.ok) {
    const msg = await res.text().catch(() => res.statusText);
    if (res.status === 401 && msg.includes('login_required')) goToLogin();
    throw new Error(msg || `HTTP ${res.status}`);
  }
  const ct = res.headers.get('content-type') || '';
  return ct.includes('application/json') ? res.json() : res.text();
}

const body = (v) => JSON.stringify(v);

export const overlaysApi = {
  /** -> { overlays: [{ id, name, items, obs, hide_when_done }], active: [id] } */
  list: () => req('/api/overlays'),
  /** Create or replace (the id comes from the console). -> { overlay, active } */
  save: (ov) => req(`/api/overlays/${encodeURIComponent(ov.id)}`, { method: 'PUT', body: body(ov) }),
  remove: (id) => req(`/api/overlays/${encodeURIComponent(id)}`, { method: 'DELETE' }),
  setActive: (id, on) => req(`/api/overlays/${encodeURIComponent(id)}/active`, { method: 'POST', body: body({ on }) }),
  allOff: () => req('/api/overlays/all-off', { method: 'POST' }),
  /** The file dialog on the computer running OpenWorship. -> { path } (null when cancelled) */
  pickImage: () => req('/api/overlays/pick-image', { method: 'POST' }),

  /** ref: { song_id } or { custom_id } -> { items: { [verse key | slide index]: [item] } } */
  slideItemsOf: (ref) =>
    req(ref.song_id != null ? `/api/slide-items?song_id=${ref.song_id}` : `/api/slide-items?custom_id=${ref.custom_id}`),
  /** ref: { song_id, key } or { custom_id, index }; no items removes them. -> { items } */
  saveSlideItems: (ref, items) => req('/api/slide-items', { method: 'PUT', body: body({ ...ref, items }) }),
  /** -> { songs: { [id]: [key] }, custom: { [id]: [index] } } */
  index: () => req('/api/slide-items/index')
};
