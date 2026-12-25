import { api } from '../api.js';

/** Quick search (Ctrl+K): a song, or a Bible reference. */
export class Search {
  // Omni-search palette (Ctrl+K)
  open = $state(false);
  query = $state('');
  songs = $state([]);
  inputEl = $state(null);
  // Omni-search handlers
  #timer = null;

  onInput = () => {
    clearTimeout(this.#timer);
    this.#timer = setTimeout(async () => {
      this.songs = await api.searchSongs(this.query, 8);
    }, 60);
  };

  onSubmit = async (e) => {
    if (e.key !== 'Enter') return;
    e.preventDefault();
    const goLive = e.shiftKey;
    const q = this.query.trim();
    if (!q) return;

    // Try Bible reference first if it contains a digit
    if (this.app.bibles.selected && /\d/.test(q)) {
      try {
        const item = await api.lookupBibleRef(this.app.bibles.selected, q);
        if (goLive) await api.setLive(item, 0);
        else await api.setPreview(item, 0);
        this.open = false;
        return;
      } catch {
        // fall through to song
      }
    }
    if (this.songs.length > 0) {
      await this.app.songs.open(this.songs[0].id, goLive);
      this.open = false;
    }
  };

  constructor(app) {
    this.app = app;
  }
}
