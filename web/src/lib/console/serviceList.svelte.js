import { api } from '../api.js';
import { ask } from '../ask.js';

export function delayLabel(item) {
  return item.auto_play?.mode && item.auto_play.mode !== 'off' ? ` (${item.auto_play.interval_secs}s)` : '';
}

/** The service manager: selection, expanded items, adding, removing and stepping through items. */
export class ServiceList {
  /** The selected item, by its id: it stays selected when a phone moves it, and none is when it is gone. */
  selectedId = $state(null);
  get selected() {
    const at = this.selectedId == null ? -1 : this.app.server.service.findIndex((i) => i.id === this.selectedId);
    return at < 0 ? null : at;
  }
  set selected(row) {
    this.selectedId = this.app.server.service[row]?.id ?? null;
  }
  expanded = $state({}); // item id -> true when its slides are shown (OpenLP expand/collapse)
  #seenIds = new Set();
  #idsKnown = false;

  remove = async (id) => {
    const item = this.app.server.service.find((i) => i.id === id);
    if (!item) return;
    if (this.app.server.settings?.confirm_service_delete) {
      if (!(await ask(this.app.t('confirm_remove_service_item').replace('{title}', item.title || ''), this.app.t('remove_from_service')))) return;
    }
    api.serviceRemove(id);
    if (this.selectedId === id) this.selectedId = null;
  };

  /** One place up (-1) or down (1). */
  move = (id, by) => {
    const at = this.app.server.service.findIndex((i) => i.id === id);
    if (at < 0 || !this.app.server.service[at + by]) return;
    this.selectedId = id;
    api.serviceMove(id, at + by);
  };

  /** Undo (or redo) the last change to the list, whoever made it. Live stays as it is. Quick
      presses go one after another. */
  undo = (redo = false) => {
    const done = this.#undoing.then(() => api.serviceUndo(redo));
    this.#undoing = done.catch(() => {});
    return done;
  };
  #undoing = Promise.resolve();

  // What the library adds to the service. Classic appends, as OpenLP does. Show puts it right
  // after the live service item (or the selected one when nothing from the service is live), so
  // it comes up next; adding more while the same item is live places each after the one added
  // before it, so they keep the order they were added in.
  #addedAfter = null; // { anchor: id of the live/selected item, id: id of the last added }

  add = async (item) => {
    const base = this.app.layout.mode === 'show' ? (this.app.show.liveRow >= 0 ? this.app.show.liveRow : (this.selected ?? -1)) : -1;
    if (base < 0 || base >= this.app.server.service.length) {
      this.#addedAfter = null;
      return api.serviceAdd(item);
    }
    const anchor = this.app.server.service[base].id;
    let pos = base + 1;
    if (this.#addedAfter?.anchor === anchor) {
      const at = this.app.server.service.findIndex((s) => s.id === this.#addedAfter.id);
      if (at >= pos) pos = at + 1;
    }
    const snap = pos >= this.app.server.service.length ? await api.serviceAdd(item) : await api.serviceInsert(pos, item);
    const added = snap?.service?.[Math.min(pos, (snap?.service?.length ?? 1) - 1)];
    this.#addedAfter = added ? { anchor, id: added.id } : null;
    return snap;
  };

  /** OpenLP "Auto play slides Loop/Once": toggles; the delay defaults to the Live delay. */
  setAutoPlay = (item, mode) => {
    const cur = item.auto_play?.mode || 'off';
    const next = cur === mode ? 'off' : mode;
    api.serviceAutoPlay(item.id, next, item.auto_play?.interval_secs || this.app.server.autoLoop.interval_secs);
  };

  setAutoPlayDelay = (item) => {
    const v = prompt(this.app.t('auto_play_delay_prompt'), String(item.auto_play?.interval_secs || this.app.server.autoLoop.interval_secs));
    if (v == null) return;
    const secs = Math.max(0, Math.min(180, Math.round(Number(v) || 0)));
    // As OpenLP: a delay turns Loop on, a delay of 0 turns auto play off.
    const mode = secs === 0 ? 'off' : item.auto_play?.mode && item.auto_play.mode !== 'off' ? item.auto_play.mode : 'loop';
    api.serviceAutoPlay(item.id, mode, secs);
  };

  /** Next/previous service item goes live (OpenLP's next/previous service item). */
  step = (delta) => {
    if (!this.app.server.service.length) return;
    const cur = this.app.server.activeServiceIdx ?? (delta > 0 ? -1 : this.app.server.service.length);
    const next = Math.max(0, Math.min(this.app.server.service.length - 1, cur + delta));
    if (next === this.app.server.activeServiceIdx) return;
    this.selected = next;
    api.serviceSelect(this.selectedId, true);
  };

  toggleExpand = (item, e) => {
    e?.stopPropagation();
    this.expanded = { ...this.expanded, [item.id]: !this.expanded[item.id] };
  };

  /** Click on a slide under an expanded service item: preview (or go live) at that slide. */
  openSlide = (item, slideIdx, live) => {
    this.selectedId = item.id;
    // In one step: the hall doesn't see the first slide on the way.
    return live ? api.setLive(item, slideIdx) : api.setPreview(item, slideIdx);
  };

  constructor(app) {
    this.app = app;
    $effect(() => {
      const items = this.app.server.service || [];
      if (!this.#idsKnown) {
        this.#seenIds = new Set(items.map((i) => i.id));
        this.#idsKnown = true;
        return;
      }
      if (this.app.server.settings?.expand_new_service_items) {
        let added = null;
        for (const it of items) {
          if (!this.#seenIds.has(it.id)) {
            added = added || { ...this.expanded };
            added[it.id] = true;
          }
        }
        if (added) this.expanded = added;
      }
      this.#seenIds = new Set(items.map((i) => i.id));
    });
  }
}
