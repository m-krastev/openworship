import { api } from '../api.js';
import { canAdd, wantsWindow } from '../webPage.js';

/** Adding a web page to the service and changing one (WebPageDialog). */
export class WebPages {
  // While the dialog is open: { id: the item's or null, url, title, window, found, checking, error }.
  // `found`: what the server saw at `checked` (src/webpage.rs, /api/web/check).
  draft = $state(null);

  startNew = () => {
    this.draft = { id: null, url: '', title: '', window: false, found: null, checked: '', checking: false, error: '' };
  };

  edit = (item) => {
    this.draft = { id: item.id, url: item.web.url, title: item.title, window: item.web.window, found: null, checked: item.web.url, checking: false, error: '' };
    this.check();
  };

  /** The address was looked at as it stands now. */
  ready = $derived(!!this.draft && this.draft.url.trim() === this.draft.checked && !this.draft.checking && canAdd(this.draft.found));

  check = async () => {
    const d = this.draft;
    if (!d || !d.url.trim() || d.checking) return;
    d.checking = true;
    d.error = '';
    d.found = null;
    const typed = d.url.trim();
    try {
      const found = await api.checkWebPage(typed);
      // Closed, or typed on meanwhile.
      if (this.draft !== d || d.url.trim() !== typed) return;
      const same = found.url === d.checked;
      d.found = found;
      d.url = d.checked = found.url;
      // The item's own title and choice stay, unless it is about another page now.
      if (!same || !d.title.trim()) d.title = found.title || d.title;
      if (!same) d.window = wantsWindow(found);
    } catch (e) {
      if (this.draft === d) d.error = e.message;
    } finally {
      d.checking = false;
    }
  };

  #page = () => ({ id: this.draft.id ?? '', url: this.draft.url, title: this.draft.title, window: this.draft.window });

  /** `then`: 'preview' | 'service' | 'save'. */
  finish = async (then) => {
    const d = this.draft;
    if (!this.ready) return;
    try {
      if (then === 'save') await api.changeWebPage(this.#page());
      else {
        const item = await api.webPageItem(this.#page());
        if (then === 'preview') await api.setPreview(item, 0);
        else await this.app.serviceList.add(item);
      }
      if (this.draft === d) this.draft = null;
    } catch (e) {
      d.error = this.app.t(`web_why_${e.message}`);
    }
  };

  /** The live page's site doesn't let itself be shown in the slides: a window, now and next time. */
  liveInWindow = async () => {
    const item = this.app.server.live?.item;
    if (item?.web) await api.changeWebPage({ id: item.id, url: item.web.url, title: item.title, window: true });
  };

  constructor(app) {
    this.app = app;
  }
}
