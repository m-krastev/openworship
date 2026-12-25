/**
 * What an open dialog needs from the page, without a library: it takes the focus and keeps Tab
 * inside, the newest one alone answers Escape, and the focus goes back when it closes.
 *
 * Only Escape and Tab are handled. Every other key goes on to the console, which decides what may
 * run behind a dialog (lib/console/dialogs.svelte.js, openNames).
 */

/** The open dialogs, the newest last. */
const layers = [];

const FOCUSABLE =
  'a[href], button:not(:disabled), input:not(:disabled):not([type="hidden"]), select:not(:disabled), textarea:not(:disabled), iframe, [tabindex]';

function focusables(node) {
  return [...node.querySelectorAll(FOCUSABLE)].filter((el) => el.tabIndex >= 0 && el.getClientRects().length > 0);
}

export function isTextField(el) {
  if (!el) return false;
  if (el.isContentEditable || el.tagName === 'TEXTAREA' || el.tagName === 'SELECT') return true;
  return el.tagName === 'INPUT' && !['button', 'checkbox', 'radio', 'range', 'color', 'submit'].includes(el.type);
}

let backwards = false; // the last Tab was Shift+Tab

// Capture: a dialog that takes keys for itself (the shortcuts dialog) can't let Tab out.
function onTab(e) {
  if (e.key !== 'Tab' || e.ctrlKey || e.metaKey || e.altKey) return;
  backwards = e.shiftKey;
  const top = layers.at(-1);
  const list = focusables(top.node);
  const active = document.activeElement;
  const inside = top.node.contains(active);
  if (!list.length) {
    e.preventDefault();
    top.node.focus({ preventScroll: true });
  } else if (!inside || active === (backwards ? list[0] : list.at(-1)) || (backwards && active === top.node)) {
    e.preventDefault();
    (backwards ? list.at(-1) : list[0]).focus();
  }
}

// Tab can still slip out past the ends (a radio group is one stop, not one per button).
function onFocusIn(e) {
  const top = layers.at(-1);
  if (top.node.contains(e.target)) return;
  const list = focusables(top.node);
  ((backwards ? list.at(-1) : list[0]) ?? top.node).focus({ preventScroll: true });
}

// Bubble, on the window: a field or a menu inside the dialog that uses Escape itself comes first.
// One listener for all dialogs, so one press never closes two.
function onEscape(e) {
  if (e.key !== 'Escape' || e.defaultPrevented || e.isComposing) return;
  e.preventDefault();
  layers.at(-1).escape(e);
}

function listen(on) {
  const f = on ? 'addEventListener' : 'removeEventListener';
  window[f]('keydown', onTab, true);
  window[f]('keydown', onEscape);
  document[f]('focusin', onFocusIn);
}

/** May the focus go back to this element? Inside another open dialog, always. On the console only
    to something reached with the keyboard, and never into a text field or a list that takes the
    arrow keys (data-no-focus-return): otherwise the next key or clicker press would press the
    button again, type or move the list instead of the slides. */
function mayReturnTo(el, byKeyboard) {
  if (!el?.isConnected || el === document.body) return false;
  if (layers.length) return layers.at(-1).node.contains(el);
  return byKeyboard && !isTextField(el) && !el.closest('[data-no-focus-return]');
}

/** Attachment for a dialog's panel (tabindex="-1"). */
export function dialogLayer(escape) {
  return (node) => {
    const before = node.contains(document.activeElement) ? null : document.activeElement;
    const byKeyboard = !!before?.matches(':focus-visible');
    const layer = { node, escape };
    layers.push(layer);
    if (layers.length === 1) listen(true);
    // The dialog opened last is on top, wherever it stands in the page.
    if (node.parentElement) node.parentElement.style.zIndex = `calc(var(--z-overlay) + ${layers.length})`;
    if (!node.contains(document.activeElement)) {
      (node.querySelector('[autofocus], [data-autofocus]') ?? node).focus({ preventScroll: true });
    }
    return () => {
      const active = document.activeElement;
      const hadFocus = !active || active === document.body || node.contains(active);
      layers.splice(layers.indexOf(layer), 1);
      if (!layers.length) listen(false);
      if (!hadFocus) return;
      if (mayReturnTo(before, byKeyboard)) before.focus({ preventScroll: true });
      else layers.at(-1)?.node.focus({ preventScroll: true });
    };
  };
}
