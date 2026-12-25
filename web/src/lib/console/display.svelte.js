import { api } from '../api.js';
import { isLocalConsole, programScreens } from '../screens.js';

/** The projector window: opening it on a screen, and saying why it could not open by itself. */
export class Display {
  picker = $state(null); // { screens: [...], chosen, note }
  // Projector window at startup, like OpenLP: reopen it on the monitor chosen last time, but only
  // from the computer running OpenWorship, only if that monitor is connected, and never twice.
  notice = $state(null); // { text, pick, extend } shown when it couldn't open by itself

  /** List monitors (Window Management API in Chrome/Edge) so the operator can pick the projector. */
  openPicker = async () => {
    let note = '';
    let screens = await programScreens(this.app.t('screen'));
    try {
      if (!screens.length && 'getScreenDetails' in window) {
        const details = await window.getScreenDetails();
        screens = details.screens.map((sc, i) => ({
          index: i,
          label: sc.label || `${this.app.t('screen')} ${i + 1}`,
          left: sc.left,
          top: sc.top,
          width: sc.width,
          height: sc.height,
          primary: sc.isPrimary
        }));
      }
    } catch {
      note = this.app.t('screen_permission');
    }
    if (screens.length === 0) {
      // Without the API we only know this screen; assume a projector extends the desktop to the right.
      const w = window.screen.width;
      const h = window.screen.height;
      screens = [
        { index: 0, label: `${this.app.t('screen')} 1 (${this.app.t('screen_this')})`, left: 0, top: 0, width: w, height: h, primary: true },
        { index: 1, label: `${this.app.t('screen')} 2 (${this.app.t('screen_right')})`, left: w, top: 0, width: w, height: h, primary: false }
      ];
      if (!note) note = this.app.t('screen_guess');
    }
    const chosen = Math.max(0, screens.findIndex((x) => !x.primary));
    this.picker = { screens, chosen, note, error: '' };
  };

  launch = async (sc, auto = false, customGeometry = false) => {
    try {
      const res = await fetch('/api/display/launch', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          left: sc.left,
          top: sc.top,
          width: sc.width,
          height: sc.height,
          index: sc.index ?? null,
          label: sc.label ?? null,
          device: sc.device ?? '',
          auto,
          custom_geometry: customGeometry
        })
      });
      if (!res.ok) throw new Error(await res.text());
      this.picker = null;
      this.notice = null;
    } catch (e) {
      if (auto) {
        this.notice = { text: `${this.app.t('screen_launch_failed')}: ${e.message}`, pick: true };
        return;
      }
      // Fall back to a positioned browser window (double-click it for fullscreen).
      const w = window.open('/display', 'openworship-display', `left=${sc.left},top=${sc.top},width=${sc.width},height=${sc.height}`);
      this.picker = w ? null : { ...this.picker, error: `${this.app.t('screen_launch_failed')}: ${e.message}` };
    }
  };

  autoOpen = async (saved) => {
    if (!isLocalConsole || !saved?.open_on_start) return;
    const status = await fetch('/api/display/launch').then((r) => r.json()).catch(() => null);
    // The projector copies the console (Windows+P, "Duplicate"): there is no second screen to fill.
    if (status?.duplicated) this.notice = { text: this.app.t('display_duplicated'), extend: true };
    // On Windows the program opens the projector window itself (src/screens.rs).
    if (!status || status.managed || status.display_open || !saved.display_screen) return;
    const want = saved.display_screen;
    if (!status.browser_available) {
      this.notice = { text: this.app.t('display_auto_no_browser'), pick: true };
      return;
    }
    let perm = 'unsupported';
    try {
      perm = (await navigator.permissions.query({ name: 'window-management' })).state;
    } catch {}
    if (perm !== 'granted' || !('getScreenDetails' in window)) {
      // Asking for permission needs a click; offer the one-click button instead.
      this.notice = { text: this.app.t('display_auto_click').replace('{screen}', want.label || `${this.app.t('screen')} ${want.index + 1}`), open: want };
      return;
    }
    let screens = [];
    try {
      screens = (await window.getScreenDetails()).screens;
    } catch {}
    const same = (sc) => sc.width === want.width && sc.height === want.height;
    const match =
      screens.find((sc) => sc.label && sc.label === want.label && same(sc)) ||
      screens.find((sc) => sc.left === want.left && sc.top === want.top && same(sc));
    if (!match) {
      this.notice = { text: this.app.t('display_auto_missing').replace('{screen}', want.label || `${this.app.t('screen')} ${want.index + 1}`), pick: true };
      return;
    }
    await this.launch(
      { index: screens.indexOf(match), label: match.label, left: match.left, top: match.top, width: match.width, height: match.height },
      true
    );
  };

  extend = async () => {
    this.notice = null;
    await fetch('/api/display/extend', { method: 'POST' }).catch(() => {});
  };

  /** The one-click version, for when the browser needs a click before it lists screens. */
  openRemembered = async (want) => {
    this.notice = null;
    await this.openPicker();
    const list = this.picker?.screens || [];
    const match =
      list.find((sc) => sc.label && sc.label === want.label && sc.width === want.width) ||
      list.find((sc) => sc.left === want.left && sc.top === want.top && sc.width === want.width);
    if (match) await this.launch(match);
    // Otherwise the screen picker stays open to choose.
  };

  constructor(app) {
    this.app = app;
  }
}
