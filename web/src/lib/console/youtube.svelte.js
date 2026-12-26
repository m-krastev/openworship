import { api } from '../api.js';
import { isRunning } from '../youtube.js';

const POLL_MS = 1000;

/** Downloading from YouTube (src/youtube): one thing at a time, the same for every console. */
export class YouTube {
  /** The link field in the Media tab. */
  open = $state(false);
  link = $state('');
  /** { ready, allowed, job } from the server. */
  status = $state.raw(null);
  /** Why it was not started, as a code. */
  refused = $state('');
  job = $derived(this.status?.job ?? null);
  /** The last video that came: { path, mine }. The Media tab's list looks at it. */
  arrived = $state.raw(null);
  running = $derived(isRunning(this.job));

  /** Ask now, and again each second while something is going on. */
  look = async () => {
    clearTimeout(this.timer);
    let next;
    try {
      next = await api.youtube();
    } catch {
      // OpenWorship is restarting: the next look says.
      if (this.running) this.timer = setTimeout(this.look, POLL_MS);
      return;
    }
    const wasRunning = this.running;
    this.status = next;
    if (this.running) {
      clearTimeout(this.timer);
      this.timer = setTimeout(this.look, POLL_MS);
    } else if (wasRunning) {
      const mine = this.mine;
      this.mine = false;
      if (this.job?.path) this.#arrived(this.job.path, mine);
    }
  };

  async #arrived(path, mine) {
    const { media } = this.app;
    this.arrived = { path, mine };
    // Chosen for the one who asked for it; on the other consoles something else may be.
    if (mine) media.path = path;
    media.list = await api.mediaLibrary().catch(() => media.list);
  }

  #start = async (ask) => {
    this.refused = '';
    try {
      await ask();
    } catch (e) {
      this.refused = e.message;
      return false;
    }
    // Running from now on, also if it is over by the first look.
    this.status = { ...this.status, job: { phase: 'looking' } };
    await this.look();
    return true;
  };

  download = async () => {
    if (!this.link.trim() || this.running) return;
    this.mine = true;
    if (await this.#start(() => api.youtubeDownload(this.link.trim()))) this.link = '';
  };

  getProgram = () => this.#start(api.youtubeGetProgram);

  /** Stops it, or puts away what is said about the last one. */
  cancel = async () => {
    this.refused = '';
    await api.youtubeCancel().catch(() => {});
    await this.look();
  };

  constructor(app) {
    this.app = app;
    $effect(() => {
      if (this.app.library.tab === 'media' && this.app.library.mediaKind === 'video') this.look();
    });
    $effect(() => () => clearTimeout(this.timer));
  }
}
