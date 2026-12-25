import { api } from '../api.js';
import { ask } from '../ask.js';

export function delayLabel(item) {
  return item.auto_play?.mode && item.auto_play.mode !== 'off' ? ` (${item.auto_play.interval_secs}s)` : '';
}

/** The service manager: selection, expanded items, adding, removing and stepping through items. */
export class ServiceList {
  selected = $state(null);
  expanded = $state({}); // item id -> true when its slides are shown (OpenLP expand/collapse)
  #seenIds = new Set();
  #idsKnown = false;
  loopInterval = $state(8);

  remove = async (idx) => {
    if (idx == null || idx < 0 || idx >= this.app.server.service.length) return;
    if (this.app.server.settings?.confirm_service_delete) {
      const { id, title } = this.app.server.service[idx];
      if (!(await ask(this.app.t('confirm_remove_service_item').replace('{title}', title || ''), this.app.t('remove_from_service')))) return;
      idx = this.app.server.service.findIndex((i) => i.id === id); // a phone may have moved it meanwhile
      if (idx < 0) return;
    }
    api.serviceRemove(idx);
    if (this.selected === idx) this.selected = null;
  };

  /** Undo (or redo) the last change to the list, whoever made it. Live stays as it is. */
  undo = async (redo = false) => {
    if (!(redo ? this.app.server.serviceRedo : this.app.server.serviceUndo)) return;
    const id = this.app.server.service[this.selected]?.id;
    const snap = await api.serviceUndo(redo);
    // The rows moved: the same item stays selected, or none (Delete must not hit another one).
    const at = id ? snap.service.findIndex((i) => i.id === id) : -1;
    this.selected = at >= 0 ? at : null;
  };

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
  setAutoPlay = (idx, item, mode) => {
    const cur = item.auto_play?.mode || 'off';
    const next = cur === mode ? 'off' : mode;
    api.serviceAutoPlay(idx, next, item.auto_play?.interval_secs || this.loopInterval);
  };

  setAutoPlayDelay = (idx, item) => {
    const v = prompt(this.app.t('auto_play_delay_prompt'), String(item.auto_play?.interval_secs || this.loopInterval));
    if (v == null) return;
    const secs = Math.max(0, Math.min(180, Math.round(Number(v) || 0)));
    // As OpenLP: a delay turns Loop on, a delay of 0 turns auto play off.
    const mode = secs === 0 ? 'off' : item.auto_play?.mode && item.auto_play.mode !== 'off' ? item.auto_play.mode : 'loop';
    api.serviceAutoPlay(idx, mode, secs);
  };

  /** Next/previous service item goes live (OpenLP's next/previous service item). */
  step = (delta) => {
    if (!this.app.server.service.length) return;
    const cur = this.app.server.activeServiceIdx ?? (delta > 0 ? -1 : this.app.server.service.length);
    const next = Math.max(0, Math.min(this.app.server.service.length - 1, cur + delta));
    if (next === this.app.server.activeServiceIdx) return;
    this.selected = next;
    api.serviceSelect(next, true);
  };

  toggleExpand = (item, e) => {
    e?.stopPropagation();
    this.expanded = { ...this.expanded, [item.id]: !this.expanded[item.id] };
  };

  /** Click on a slide under an expanded service item: preview (or go live) at that slide. */
  openSlide = async (idx, slideIdx, live) => {
    this.selected = idx;
    await api.serviceSelect(idx, live);
    if (live) await api.liveSelectSlide(slideIdx);
    else await api.setPreviewSlide(slideIdx);
  };

  constructor(app) {
    this.app = app;
    $effect(() => {
      if (this.selected != null && this.selected >= this.app.server.service.length) this.selected = null;
    });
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
