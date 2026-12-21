// Song favourites (the star in the song library). The server keeps them in
// openworship_favourites.json and sends the list of starred song ids in every state snapshot
// (`favourite_songs`), so the console and phones show the same stars.
//
// Search results keep their order and favourites are marked with a star, rather than being
// moved to the top: Enter sends the first result, and the operator who types "79" or a title
// expects that song first, not a favourite that only half matches. The "Favourites" filter
// shows only the starred songs, in the same order.

const LS_ONLY = 'ow-songs-favourites-only';

/** The starred ids as a Set (the snapshot may not have the field yet). */
export function favouriteSet(ids) {
  return new Set(Array.isArray(ids) ? ids : []);
}

/** The songs to list: all of them, or only the favourites (order unchanged). */
export function filterFavourites(songs, favs, onlyFavourites) {
  const list = Array.isArray(songs) ? songs : [];
  if (!onlyFavourites) return list;
  return list.filter((s) => favs.has(s.id));
}

/** Whether a click on the star of song `id` stars it (true) or unstars it (false). */
export function toggledValue(favs, id) {
  return !favs.has(id);
}

export function loadFavouritesOnly(storage = globalThis.localStorage) {
  try {
    return storage?.getItem(LS_ONLY) === '1';
  } catch {
    return false;
  }
}

export function saveFavouritesOnly(on, storage = globalThis.localStorage) {
  try {
    storage?.setItem(LS_ONLY, on ? '1' : '0');
  } catch {
    /* private mode or storage full: the choice just isn't remembered */
  }
}
