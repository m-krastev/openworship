import { api } from './api.js';
import { afterSave, changeRequest, entry, fileName, moved } from './songAudio.js';

/**
 * The linked audio of the song in the editor. Only a list until `save`: nothing is copied or
 * deleted before that, so Cancel has nothing to undo.
 */
export class SongAudio {
  items = $state.raw([]);
  removed = $state.raw([]); // linked files taken out of the list
  library = $state.raw(null); // the media library's audio, once asked for
  error = $state('');
  ready = $state(false);
  #start = $state('');
  #loads = 0;

  dirty = $derived(this.ready && this.#now() !== this.#start);

  constructor(t) {
    this.t = t;
  }

  #now() {
    return JSON.stringify(changeRequest(this.items, this.removed));
  }

  #set(items) {
    this.items = items;
    this.removed = [];
    this.#start = JSON.stringify(changeRequest(items.filter((i) => i.id != null), []));
    this.ready = true;
  }

  load = async (songId) => {
    const mine = ++this.#loads;
    this.ready = false;
    this.items = [];
    this.removed = [];
    this.library = null;
    this.error = '';
    if (songId == null) return this.#set([]);
    try {
      const res = await api.songAudio(songId);
      if (mine === this.#loads) this.#set(res.audio.map(entry));
    } catch (e) {
      if (mine === this.#loads) this.error = e.message;
    }
  };

  pick = async () => {
    const mine = this.#loads;
    this.error = '';
    try {
      const { paths } = await api.pickSongAudio();
      if (mine === this.#loads) this.items = [...this.items, ...paths.map((path) => entry({ path, name: fileName(path) }))];
    } catch (e) {
      this.error = e.message;
    }
  };

  /** Show the media library's audio, or put it away again. */
  toggleLibrary = async () => {
    if (this.library) {
      this.library = null;
      return;
    }
    this.error = '';
    try {
      this.library = (await api.mediaLibrary()).filter((m) => m.kind === 'audio');
    } catch (e) {
      this.error = e.message;
    }
  };

  addFromLibrary = (m) => {
    this.items = [...this.items, entry({ media_id: m.id, name: m.name })];
  };

  move = (i, step) => {
    this.items = moved(this.items, i, step);
  };

  remove = (i) => {
    const gone = this.items[i];
    if (gone.id != null) this.removed = [...this.removed, gone];
    this.items = this.items.filter((x) => x !== gone);
  };

  /**
   * After the song itself is saved. `changed`: the song's audio is different now; `error`: what
   * to tell the operator (the song's other changes are saved either way).
   */
  save = async (songId) => {
    if (!this.dirty) return { changed: false, error: '' };
    try {
      const res = await api.saveSongAudio(songId, changeRequest(this.items, this.removed));
      this.#set(afterSave(this.items, res));
      return { changed: true, error: res.failed.length ? this.t('sa_some_failed') : '' };
    } catch (e) {
      return { changed: false, error: this.t('sa_failed').replace('{msg}', e.message) };
    }
  };
}
