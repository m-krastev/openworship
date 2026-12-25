// What Undo and Redo of the service list are about, for their buttons' tooltips. A step is what
// the server says (src/service_history.rs): { what: 'remove', title: 'Amazing Grace' }.

/** "Undo: remove “Amazing Grace”", or that there is nothing to undo. */
export function stepTip(t, step, redo = false) {
  if (!step) return t(redo ? 'service_redo_none' : 'service_undo_none');
  // The title goes in last, and as a function: it may hold "{what}" or "$&" itself.
  const text = t(redo ? 'redo_what' : 'undo_what').replace('{what}', t(`step_${step.what}`));
  return text.replace('{title}', () => step.title || '…');
}
