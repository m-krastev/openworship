import { api } from '../api.js';
import { ask } from '../ask.js';
import { favouriteSet, filterFavourites, loadFavouritesOnly, toggledValue } from '../favourites.js';

// OpenLP lists the whole library; 10k covers any real church library.
export const SONG_LIST_LIMIT = 10000;

/** The song library: search, favourites, and what is done with a song. */
export class Songs {
  query = $state('');
  list = $state([]);
  searchMode = $state('all');
  selectedId = $state(null);

  refresh = async () => {
    this.list = await api.searchSongs(this.query, SONG_LIST_LIMIT, this.searchMode);
  };

  // Song favourites: stars from the snapshot, and the "Favourites" filter (lib/favourites.js).
  favouritesOnly = $state(loadFavouritesOnly());
  // Built again only when the favourites change (favouriteIds above), not on every Live step.
  favourites = $derived(favouriteSet(this.app.server.favouriteIds));
  shown = $derived(filterFavourites(this.list, this.favourites, this.favouritesOnly));

  toggleFavourite = async (s) => {
    try {
      await api.setFavourite(s.id, toggledValue(this.favourites, s.id));
    } catch (e) {
      alert(`${this.app.t('fav_failed')}: ${e.message}`);
    }
  };

  #timer = null;

  onSearchInput = () => {
    clearTimeout(this.#timer);
    this.#timer = setTimeout(async () => {
      this.list = await api.searchSongs(this.query, SONG_LIST_LIMIT, this.searchMode);
    }, 90);
  };

  open = async (id, goLive = false) => {
    const item = await api.getSong(id);
    if (goLive) await api.setLive(item, 0);
    else await api.setPreview(item, 0);
  };

  addToService = async (id) => {
    const item = await api.getSong(id);
    await this.app.serviceList.add(item);
  };

  onSaved = async (res) => {
    this.list = await api.searchSongs(this.query, SONG_LIST_LIMIT, this.searchMode);
    if (res?.item) {
      await api.setPreview(res.item, 0);
    }
  };

  remove = async (s) => {
    if (!(await ask(this.app.t('confirm_delete_song').replace('{title}', s.title), this.app.t('delete_song')))) return;
    await api.deleteSong(s.id);
    this.list = await api.searchSongs(this.query, SONG_LIST_LIMIT, this.searchMode);
  };

  constructor(app) {
    this.app = app;
    // A selection that no longer exists (a song deleted or filtered out of the list, a service item
    // removed from another console or the phone) is dropped, so the toolbar buttons that act on it
    // are disabled instead of failing.
    $effect(() => {
      if (this.selectedId != null && !this.shown.some((s) => s.id === this.selectedId)) this.selectedId = null;
    });
    $effect(() => {
      // Keep the keyboard-selected song visible in the list.
      this.selectedId;
      queueMicrotask(() => document.querySelector('.songs-list .compact-row.selected')?.scrollIntoView({ block: 'nearest' }));
    });
  }
}
