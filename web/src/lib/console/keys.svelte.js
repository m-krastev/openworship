import { api } from '../api.js';
import { actionForEvent, buildKeymap, comboFromEvent, effectiveBindings, formatCombo, parseCombo, worksWhileTyping } from '../shortcuts.js';

// The slides in the Preview and Live panels (list rows and grid cards).
const SLIDE_ROWS = '.deck-panel .slide-card, .deck-panel .sg-card, .show-panel .sg-card, .show-preview .sg-card';
// Keys that move and pick in a list. In the library (Songs, Bibles, Custom, Media, Images,
// Presentations, Planning Center) they belong to that list and never change Live; clicker keys
// (PgUp/PgDn, ".", F5) and the verse/blank letters still work from there.
const LIST_KEYS = new Set(['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'Enter', 'Space']);
// What a presentation clicker sends: nobody chooses from a list with these.
const CLICKER_KEYS = new Set(['PageUp', 'PageDown', 'F5']);
function isTypingTarget(el, key) {
  if (!el) return false;
  const tag = el.tagName;
  // (A list that has just given its keys back: LoopButton.)
  if (tag === 'SELECT') return !CLICKER_KEYS.has(key) && document.activeElement === el;
  return tag === 'INPUT' || tag === 'TEXTAREA' || el.isContentEditable;
}

/** The console's keyboard: the operator's shortcuts (lib/shortcuts.js) and what each one does. */
export class Keys {
  // Keyboard shortcuts: a table of named actions (lib/shortcuts.js) whose keys the operator can
  // change in Settings → Configure Shortcuts. These are what each action does.
  #handlers = {
    open_service: () => this.app.serviceFile.open(),
    save_service: () => this.app.serviceFile.save(),
    print_service: () => this.app.dialogs.openPrint(),
    quick_search: () => {
      this.app.search.open = !this.app.search.open;
      if (this.app.search.open) {
        this.app.search.query = '';
        this.app.search.songs = this.app.songs.list.slice(0, 8);
        setTimeout(() => this.app.search.inputEl?.focus(), 20);
      }
    },
    alerts: () => this.app.alerts.show(),
    configure: () => this.app.dialogs.openSettings('general'),
    go_live: (e) => {
      // On a focused button the key presses that button instead. Not on a slide of the Preview
      // or Live list/grid: clicking one already selected it, so the key is go-live there too.
      const btn = e.target?.closest?.('button, a, [role="button"], summary');
      if ((btn && !btn.matches(SLIDE_ROWS)) || !this.app.server.preview?.item) return false;
      // Show layout: the Preview is only on screen while its area is open.
      if (this.app.layout.mode === 'show' && !this.app.show.previewOpen) return false;
      api.previewToLive();
      // Like OpenLP after "go live": the keys drive Live again, not the Preview slides.
      if (btn && e.target.closest('.deck-panel:not(.live-panel), .show-preview')) btn.blur();
    },
    next_slide: () => api.liveNext(),
    next_slide_more: () => api.liveNext(),
    prev_slide: () => api.livePrev(),
    prev_slide_more: () => api.livePrev(),
    next_item: () => this.app.serviceList.step(1),
    next_item_more: () => this.app.serviceList.step(1),
    prev_item: () => this.app.serviceList.step(-1),
    prev_item_more: () => this.app.serviceList.step(-1),
    // "." is the blank-screen key on most presentation clickers.
    blank: () => api.setMask(this.app.server.mask === 'black' ? 'normal' : 'black'),
    theme: () => api.setMask(this.app.server.mask === 'theme' ? 'normal' : 'theme'),
    desktop: () => api.setMask(this.app.server.mask === 'desktop' ? 'normal' : 'desktop'),
    undo_live: () => api.liveUndo(),
    return_live: () => this.app.server.returnTo && api.liveReturn(),
    delete_item: () => {
      if (this.app.serviceList.selected == null || !document.activeElement?.closest?.('.service-panel')) return false;
      this.app.serviceList.remove(this.app.serviceList.selectedId);
    },
    service_undo: () => this.app.serviceList.undo(),
    service_redo: () => this.app.serviceList.undo(true),
    tag_c: () => api.liveJumpTag('C'),
    tag_b: () => api.liveJumpTag('B'),
    tag_p: () => api.liveJumpTag('P'),
    tag_i: () => api.liveJumpTag('I'),
    tag_e: () => api.liveJumpTag('E'),
    ...Object.fromEntries([1, 2, 3, 4, 5, 6, 7, 8, 9].map((n) => [`tag_v${n}`, () => api.liveJumpTag(`V${n}`)]))
  };
  bindings = $derived(effectiveBindings(this.app.server.settings?.shortcuts));
  keymap = $derived(buildKeymap(this.bindings));

  /** The keys of an action as shown in menus and tooltips ("Ctrl+S", ". / X"), or ''. */
  of = (id, all = false) => {
    const keys = (this.bindings[id] || []).filter(Boolean).map((k) => formatCombo(k));
    return all ? keys.join(' / ') : (keys[0] ?? '');
  };

  /** "Label (key)" for a button tooltip, or just the label when the action has no key. */
  tip = (label, id) => {
    const k = this.of(id, true);
    return k ? `${label} (${k})` : label;
  };

  onKeyDown = (e) => {
    if (e.key === 'Escape') {
      // An open menu or dialog answers Escape itself (lib/ui). What is left for the console: the
      // Show layout's preview area, then the operator's own shortcut.
      // In a text field (the library search) Escape is the field's own: it clears the search.
      if (this.app.layout.mode === 'show' && this.app.show.previewOpen && !isTypingTarget(e.target)) {
        // Not behind a dialog opened from the preview or the library: that dialog is what
        // Escape is about.
        if (!this.app.dialogs.anyOpen()) {
          this.app.show.closePreview();
          e.preventDefault();
        }
        return;
      }
      // Only when nothing was open can Escape be a shortcut (OpenLP's Show Desktop alternate).
      if (!this.keymap.has(comboFromEvent(e))) return;
    }
    if (this.#run(e)) return;
    // Printing the console page itself is never useful (Ctrl+P may be rebound or blocked by a dialog).
    if ((e.metaKey || e.ctrlKey) && e.code === 'KeyP') e.preventDefault();
    // Nor is the browser's page source (Ctrl+U where Undo in the service doesn't run, e.g. behind a dialog).
    if ((e.metaKey || e.ctrlKey) && e.code === 'KeyU') e.preventDefault();
    // Nor the browser's "Save page as" (Ctrl+S behind a dialog, which may save by it itself).
    if ((e.metaKey || e.ctrlKey) && e.code === 'KeyS') e.preventDefault();
    // F5 / Shift+F5 come from presentation clickers ("start slideshow"): never reload the console.
    if (e.key === 'F5' && !e.metaKey && !e.ctrlKey) e.preventDefault();
  };

  /** Run the action bound to this key, if it may run here. True when the key belongs to one. */
  #run = (e) => {
    const hit = actionForEvent(this.keymap, e);
    if (!hit) return false;
    const { action, combo } = hit;
    // Typing in a field never triggers a shortcut, except Ctrl/Alt/F-key ones meant to (Ctrl+S…).
    if (isTypingTarget(e.target, parseCombo(combo).key) && !(action.fields && worksWhileTyping(combo))) return false;
    if (LIST_KEYS.has(parseCombo(combo).key) && e.target?.closest?.('.library-panel')) return false;
    // Nothing runs behind a dialog. A dialog opener (Ctrl+K, F7, Ctrl+,) may still run while its
    // own dialog is the only one open, to close or refresh it.
    const open = this.app.dialogs.openNames();
    if (open.length && !(action.modals && open.length === 1 && open[0] === action.id)) return false;
    const run = this.#handlers[action.id];
    if (!run) return false;
    if (run(e) !== false) e.preventDefault();
    return true;
  };

  constructor(app) {
    this.app = app;
  }
}
