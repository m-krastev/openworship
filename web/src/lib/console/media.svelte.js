import { api } from '../api.js';
import { mediaItem } from '../items.js';
import { isAudioFile } from '../player.js';

/** Videos and audio in the Media tab (played by mpv). */
export class Media {
  // mpv state
  path = $state('');
  /** Counts what the operator does with the Media tab's choice: file, search, folders, kind of media, playing it. */
  changes = 0;
  /** The library in one list, for choosing files for a playlist. */
  list = $state([]);
  status = $state('');

  /** OpenLP's "Load new media": the system file dialog opens on this computer. */
  pickFiles = async () => {
    this.status = '';
    try {
      const res = await api.libPick('media');
      if (!res.chosen) return;
      this.list = await api.mediaLibrary();
      this.status = this.app.t('media_added').replace('{n}', String(res.added));
    } catch (e) {
      this.status = e.message;
    }
  };

  loop = $state(false);
  audioOnly = $state(false);

  /** The file as an item for Preview, Live or the service, with what is ticked here. */
  item = (path) => mediaItem(path, { audioOnly: this.audioOnly, loop: this.loop });

  open = async (path, goLive = false) => {
    const clean = path?.trim();
    if (!clean) return;
    this.changes += 1;
    if (goLive && (this.audioOnly || isAudioFile(clean))) {
      // Sound only (music, or a video with "Audio only" ticked) plays on under the slides: it
      // neither replaces what is live nor stops when the next song goes live.
      await api.mpvPlay(clean, this.loop, true);
      return;
    }
    const item = this.item(clean);
    if (goLive) await api.setLive(item, 0);
    else await api.setPreview(item, 0);
  };

  constructor(app) {
    this.app = app;
  }
}
