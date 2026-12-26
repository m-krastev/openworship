import { api } from '../api.js';
import { isRunning } from '../youtube.js';

const POLL_MS = 1000;

/** Downloading from YouTube (src/youtube): one thing at a time, the same for every console. */
export class YouTube {
  /** The link field in the Media tab. */
  open = $state(false);
  link = $state('');
  /** For the next download only: a number of lines, or 'sound'; null: as in Settings. */
  want = $state(null);
  /** { ready, allowed, lines, job } from the server. */
  status = $state.raw(null);
  /** Why something was not started: { code, programs }. Only this console knows. */
  refused = $state.raw(null);
  /** Until the server has answered what was asked of it. */
  asking = $state(false);
  /** The message put away here: a console that may not download can't do that for the others. */
  hidden = $state.raw(null);
  job = $derived(this.status?.job && this.status.job.id !== this.hidden ? this.status.job : null);
  /** A file that came: { path, select }. The Media tab's list looks at it. */
  arrived = $state.raw(null);
  running = $derived(isRunning(this.job));
  /** The job whose file is selected in the Media tab, or was. */
  selected = $state(null);
  /** The download asked for here: its id, and Media.changes at that moment. */
  #mine = null;
  #looks = 0;

  /** Ask now, and again each second while something is going on. */
  look = async () => {
    clearTimeout(this.timer);
    const look = ++this.#looks;
    const next = await api.youtube().catch(() => null);
    // A later one was sent: this answer may be from before what that one tells.
    if (look !== this.#looks) return;
    const wasRunning = this.running;
    // No answer: OpenWorship is restarting, the next look says.
    if (next) this.status = next;
    if (this.running) {
      this.refused = null;
      this.timer = setTimeout(this.look, POLL_MS);
    } else if (next && wasRunning && this.job?.path) {
      this.#arrived(this.job);
    }
  };

  /** Selected for the one who asked for it, unless something else was chosen here meanwhile, or is
      about to be: Play would start the wrong one. */
  async #arrived(job) {
    const { media, drag } = this.app;
    const typing = !!document.activeElement?.matches('.media-path, .lib-search input');
    if (job.id === this.#mine?.id && media.changes === this.#mine.changes && !drag.payload && !typing) this.select();
    else this.arrived = { path: job.path, select: false };
    media.list = await api.mediaLibrary().catch(() => media.list);
  }

  /** The finished file, in the Media tab. */
  select = () => {
    const { id, path } = this.job;
    this.selected = id;
    this.app.media.path = path;
    this.arrived = { path, select: true };
  };

  async #start(programs, ask) {
    if (this.asking || this.running) return null;
    this.asking = true;
    this.refused = null;
    try {
      const { id } = await ask();
      // Running from now on, also if it is over by the first look.
      this.status = { ...this.status, job: { id, programs, phase: programs ? 'downloading' : 'looking', bytes: 0, total: 0 } };
      return id;
    } catch (e) {
      this.refused = { code: e.message, programs };
      return null;
    } finally {
      this.asking = false;
    }
  }

  download = async () => {
    const link = this.link.trim();
    if (!link) return;
    const what = this.want === 'sound' ? { link, sound: true } : { link, lines: this.want ?? undefined };
    const { changes } = this.app.media;
    const id = await this.#start(false, () => api.youtubeDownload(what));
    if (id) {
      this.#mine = { id, changes };
      this.want = null;
      if (this.link.trim() === link) this.link = '';
    }
    // Also when it was refused: something else may be going on.
    await this.look();
  };

  getProgram = async () => {
    await this.#start(true, api.youtubeGetProgram);
    await this.look();
  };

  /** Stop it, for every console. */
  cancel = async () => {
    await api.youtubeCancel(this.job?.id).catch(() => {});
    await this.look();
  };

  /** Put away what is said about the last one: what only this console was told, or else the job's end. */
  dismiss = async () => {
    if (this.refused) {
      this.refused = null;
      return;
    }
    const { id } = this.job;
    this.hidden = id;
    await api.youtubeCancel(id).catch(() => {});
  };

  constructor(app) {
    this.app = app;
    $effect(() => {
      if (this.app.library.tab === 'media' && this.app.library.mediaKind === 'video') this.look();
    });
    $effect(() => () => clearTimeout(this.timer));
  }
}
