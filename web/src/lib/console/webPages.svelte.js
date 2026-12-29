import { api } from '../api.js';
import { canAdd, errorText, wantsWindow } from '../webPage.js';

/** Adding a web page to the service and changing one (WebPageDialog). */
export class WebPages {
  // While the dialog is open: { id: the item's or null, url, title, window, zoom, found, checking, saving, error }.
  // `found`: what the server saw at `checked`; `asked`: what it is looking at (src/webpage.rs, /api/web/check).
  draft = $state(null);

  startNew = () => {
    this.draft = { id: null, url: '', title: '', window: false, zoom: 100, found: null, checked: '', asked: '', checking: false, saving: false, error: '' };
  };

  edit = (item) => {
    this.draft = { id: item.id, url: item.web.url, title: item.title, window: item.web.window, zoom: item.web.zoom ?? 100, found: null, checked: item.web.url, asked: '', checking: false, saving: false, error: '' };
    this.check();
  };

  /** The address was looked at as it stands now. */
  ready = $derived(!!this.draft && this.draft.url.trim() === this.draft.checked && !this.draft.checking && canAdd(this.draft.found));

  // The look that counts.
  #seq = 0;

  /** The button has something to do: also while another address is still being looked at. */
  canCheck = $derived(!!this.draft?.url.trim() && !(this.draft.checking && this.draft.url.trim() === this.draft.asked));

  check = async () => {
    const d = this.draft;
    const typed = d?.url.trim();
    if (!typed || (d.checking && typed === d.asked)) return;
    const seq = ++this.#seq;
    d.asked = typed;
    d.checking = true;
    d.error = '';
    d.found = null;
    try {
      const found = await api.checkWebPage(typed);
      // Closed, typed on meanwhile, or another address is being looked at by now.
      if (this.draft !== d || seq !== this.#seq || d.url.trim() !== typed) return;
      const same = found.url === d.checked;
      d.found = found;
      d.url = d.checked = found.url;
      // The item's own title and choice stay, unless it is about another page now.
      if (!same || !d.title.trim()) d.title = found.title || d.title;
      if (!same) d.window = wantsWindow(found);
    } catch (e) {
      if (this.draft === d && seq === this.#seq) d.error = errorText(this.app.t, e.message);
    } finally {
      if (seq === this.#seq) d.checking = false;
    }
  };

  #page = () => ({ id: this.draft.id ?? '', url: this.draft.url, title: this.draft.title, window: this.draft.window, zoom: this.draft.zoom });

  /** `then`: 'preview' | 'service' | 'save'. */
  finish = async (then) => {
    const d = this.draft;
    if (!this.ready || d.saving) return;
    d.saving = true;
    try {
      if (then === 'save') await api.changeWebPage(this.#page());
      else {
        const item = await api.webPageItem(this.#page());
        if (then === 'preview') await api.setPreview(item, 0);
        else await this.app.serviceList.add(item);
      }
      if (this.draft === d) this.draft = null;
    } catch (e) {
      d.error = errorText(this.app.t, e.message);
    } finally {
      d.saving = false;
    }
  };

  /** The live page's site doesn't let itself be shown in the slides: a window, now and next time. */
  liveInWindow = async () => {
    const item = this.app.server.live?.item;
    if (item?.web) await api.changeWebPage({ id: item.id, url: item.web.url, title: item.title, window: true, zoom: item.web.zoom });
  };

  /** The picture in Preview isn't asked for any more (WebPagePicture); its browser may have ended. */
  resting = $state(false);
  /** Counts what is done with a page: its picture wakes up. */
  stirred = $state(0);
  stir = () => (this.stirred += 1);

  /** To the page on the projector ('live') or the one in Preview ('preview'). (Nothing to say when it is gone by now.) */
  act = (of, what) => {
    const page = this.app.server.webPages[of];
    if (!page?.controls) return;
    if (of === 'preview' && this.resting) this.stir(); // (what it does is to be seen)
    api.actOnWebPage(of, page.item_id, what).catch(() => {});
  };

  constructor(app) {
    this.app = app;
  }
}
