// The song editor's list of linked audio (OpenLP's "Linked Audio" tab): plain helpers for the
// store in songAudio.svelte.js. An entry is { key, name } plus `id` (already linked, maybe
// `missing`), `media_id` (from the media library) or `path` (picked on this computer), and
// `reason` once the server could not add it.

let nextKey = 1;
export const entry = (fields) => ({ key: nextKey++, ...fields });

export const fileName = (path) => path.split(/[\\/]/).pop();

export function moved(list, from, step) {
  const to = from + step;
  if (to < 0 || to >= list.length) return list;
  const out = [...list];
  [out[from], out[to]] = [out[to], out[from]];
  return out;
}

const ref = ({ id, name }) => ({ id, name });

/** What PUT /api/songs/{id}/audio takes. */
export function changeRequest(items, removed) {
  return {
    items: items.map((i) => (i.id != null ? ref(i) : i.media_id != null ? { media_id: i.media_id } : { path: i.path })),
    removed: removed.map(ref)
  };
}

/** The list after a save: as the server has it now, with what could not be added in its place. */
export function afterSave(items, res) {
  const reasons = new Map(res.failed.map((f) => [f.index, f.reason]));
  const saved = res.audio.map((a) => entry(a));
  const out = items.flatMap((item, i) => (reasons.has(i) ? [{ ...item, reason: reasons.get(i) }] : saved.splice(0, 1)));
  return [...out, ...saved];
}
