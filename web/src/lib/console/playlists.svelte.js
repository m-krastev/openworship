import { api } from '../api.js';
import { ask } from '../ask.js';

/** The music playlists in the Media tab. The server plays them (src/playlists_api.rs). */
export class Playlists {
  list = $state([]);
  loaded = $state(false);
  selectedId = $state(null);
  selected = $derived(this.list.find((p) => p.id === this.selectedId) || null);
  track = $state(null); // the marked track's id
  status = $state('');

  naming = $state(null); // the name dialog: { id (null: a new one), name }
  picking = $state(null); // the "add music" dialog: { query, ids }

  /** What plays now: { id, name, track, title, position, count, repeat } | null. */
  get playing() {
    return this.app.server.mpv?.playlist ?? null;
  }

  /** The media library's audio, for the "add music" dialog. */
  get audio() {
    return this.app.media.list.filter((m) => m.kind === 'audio');
  }

  get audioShown() {
    const q = (this.picking?.query || '').trim().toLowerCase();
    return q ? this.audio.filter((m) => `${m.folder || ''} ${m.name}`.toLowerCase().includes(q)) : this.audio;
  }

  /** Run a request that answers with all the playlists. */
  #run = async (request) => {
    this.status = '';
    try {
      this.list = await request;
      this.loaded = true;
      if (!this.selected) this.select(this.playing?.id ?? this.list[0]?.id ?? null);
    } catch (e) {
      this.status = e.message;
    }
  };

  select = (id) => {
    if (id !== this.selectedId) this.track = null;
    this.selectedId = id;
  };

  play = async (id, track = null) => {
    this.status = '';
    // Said here in the operator's language, not in the server's words.
    if (!this.list.find((p) => p.id === id)?.tracks.some((x) => x.exists)) {
      this.status = this.app.t('pl_none_playable');
      return;
    }
    try {
      await api.playlistPlay(id, track);
    } catch (e) {
      this.status = e.message;
    }
  };

  saveName = async () => {
    const { id, name } = this.naming;
    if (!name.trim()) return;
    this.naming = null;
    if (id) return this.#run(api.playlistChange(id, { name }));
    try {
      const made = await api.playlistCreate(name);
      await this.#run(api.playlists());
      this.select(made.id);
    } catch (e) {
      this.status = e.message;
    }
  };

  remove = async (p) => {
    if (!(await ask(this.app.t('pl_delete_confirm').replace('{name}', p.name), this.app.t('pl_delete')))) return;
    await this.#run(api.playlistDelete(p.id));
  };

  setOption = (option) => this.#run(api.playlistChange(this.selectedId, option));

  move = (delta) => {
    const ids = this.selected.tracks.map((x) => x.id);
    const from = ids.indexOf(this.track);
    const to = from + delta;
    if (from < 0 || to < 0 || to >= ids.length) return;
    ids.splice(to, 0, ...ids.splice(from, 1));
    return this.#run(api.playlistChange(this.selectedId, { tracks: ids }));
  };

  takeOut = () => {
    const ids = this.selected.tracks.map((x) => x.id);
    const at = ids.indexOf(this.track);
    if (at < 0) return;
    ids.splice(at, 1);
    this.track = ids[at] ?? ids[at - 1] ?? null;
    return this.#run(api.playlistChange(this.selectedId, { tracks: ids }));
  };

  openPicker = async () => {
    this.picking = { query: '', ids: [] };
    this.app.media.list = await api.mediaLibrary().catch(() => this.app.media.list);
  };

  /** Ticked files are added in the order they were ticked, also those a new search hides. */
  togglePick = (id) => {
    const { ids } = this.picking;
    this.picking.ids = ids.includes(id) ? ids.filter((x) => x !== id) : [...ids, id];
  };

  /** Files that aren't in the media library yet: they go there, and are ticked here. */
  pickFiles = async () => {
    const before = new Set(this.audio.map((m) => m.id));
    await this.app.media.pickFiles();
    if (this.picking) this.picking.ids = [...this.picking.ids, ...this.audio.filter((m) => !before.has(m.id)).map((m) => m.id)];
  };

  addPicked = () => {
    const ids = [...this.picking.ids];
    this.picking = null;
    if (ids.length) return this.#run(api.playlistAdd(this.selectedId, ids));
  };

  constructor(app) {
    this.app = app;
    // Changed here or on another console: read the lists again, while they are on screen.
    const version = $derived(this.app.server.snap?.playlists_version ?? 0);
    $effect(() => {
      void version;
      if (this.app.library.tab === 'media' && this.app.library.mediaKind === 'music') this.#run(api.playlists());
    });
  }
}
