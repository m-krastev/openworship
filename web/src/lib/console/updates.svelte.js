import { api } from '../api.js';
import { isLocalConsole } from '../screens.js';
import { downloadPage, failureKey } from '../updates.js';

/** After the console opens: its songs, themes and slides come first. */
const FIRST_LOOK_MS = 3000;

/** A new version of OpenWorship (src/updates.rs). The server asks GitHub, at most once a day, and
 * only when a console on this computer wants to know; a phone never sees any of this. */
export class Updates {
  local = isLocalConsole;
  /** { version, notes } when there is a newer one. */
  latest = $state.raw(null);
  dismissed = $state(false);
  checking = $state(false);
  /** What the button found, as a text's key: up_newest or up_err_… */
  result = $state('');

  #wanted = $derived(isLocalConsole && this.app.server.settings?.check_updates === true);
  /** The version the notice in the menu bar is about, if any. */
  notice = $derived(this.#wanted && !this.dismissed ? this.latest : null);

  #take = (r) => {
    this.latest = r.latest;
    this.dismissed = r.dismissed;
  };

  /** The button in Help > About. */
  check = async () => {
    if (this.checking) return;
    this.checking = true;
    this.result = '';
    try {
      this.#take(await api.checkUpdates(true));
      if (!this.latest) this.result = 'up_newest';
    } catch (e) {
      this.result = failureKey(e.message);
    } finally {
      this.checking = false;
    }
  };

  dismiss = () => {
    this.dismissed = true;
    api.dismissUpdate(this.latest.version).catch(() => {});
  };

  openDownloadPage = () => {
    window.open(downloadPage(this.app.server.lang), '_blank', 'noopener,noreferrer');
  };

  constructor(app) {
    this.app = app;
    $effect(() => {
      if (!this.#wanted) return;
      let timer;
      let gone = false;
      // The server says when the next look is due: a console left open for days asks again then.
      const look = async () => {
        let wait = 3600;
        try {
          const r = await api.checkUpdates();
          if (gone) return;
          this.#take(r);
          wait = Math.max(60, r.next_check_secs);
        } catch {
          // OpenWorship is restarting or was closed: nothing to say.
        }
        if (!gone) timer = setTimeout(look, wait * 1000);
      };
      timer = setTimeout(look, FIRST_LOOK_MS);
      return () => {
        gone = true;
        clearTimeout(timer);
      };
    });
  }
}
