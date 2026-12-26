import { untrack } from 'svelte';
import { api } from '../api.js';
import { mediaItem } from '../items.js';
import { isAudioFile } from '../player.js';

/** Videos and audio in the Media tab (played by mpv). */
export class Media {
  // mpv state
  path = $state('');
  list = $state([]);
  status = $state('');

  /** OpenLP's "Load new media": the system file dialog opens on this computer. */
  pickFiles = async () => {
    this.status = '';
    try {
      const res = await api.mediaPick();
      if (!res.paths?.length) return;
      this.list = await api.mediaLibrary();
      this.path = res.paths[0];
      this.status = this.app.t('media_added').replace('{n}', String(res.added));
    } catch (e) {
      this.status = e.message;
    }
  };

  query = $state('');
  shown = $derived.by(() => {
    const q = this.query.trim().toLowerCase();
    if (!q) return this.list;
    return this.list.filter((m) => `${m.folder || ''} ${m.name}`.toLowerCase().includes(q));
  });
  loop = $state(false);
  audioOnly = $state(false);

  open = async (path, goLive = false) => {
    const clean = path?.trim();
    if (!clean) return;
    if (goLive && (this.audioOnly || isAudioFile(clean))) {
      // Sound only (music, or a video with "Audio only" ticked) plays on under the slides: it
      // neither replaces what is live nor stops when the next song goes live.
      await api.mpvPlay(clean, this.loop, true);
      return;
    }
    const item = mediaItem(clean);
    if (goLive) {
      await api.setLive(item, 0, null, this.loop);
    } else {
      await api.setPreview(item, 0);
    }
  };

  constructor(app) {
    this.app = app;
    $effect(() => {
      if (this.app.library.tab !== 'media' || this.app.library.mediaKind !== 'video') return;
      // Untracked: an empty library is answered with a new empty list, which would ask again, and
      // so on without end.
      if (untrack(() => this.list.length === 0)) api.mediaLibrary().then((l) => (this.list = l)).catch(() => {});
    });
  }
}
