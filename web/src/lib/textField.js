// Changing the text of a field from a button, so that Ctrl+Z takes it back like typing.
import { changeBetween } from './formatText.js';

/** Make the field's text `value`, with `start`..`end` selected. */
export function setText(field, value, start, end = start) {
  const { from, to, insert } = changeBetween(field.value, value);
  field.focus();
  if (to > from || insert) {
    field.setSelectionRange(from, to);
    // (Marked as deprecated, but the only way into the browser's own undo. Without it: at once.)
    document.execCommand(insert ? 'insertText' : 'delete', false, insert);
    if (field.value !== value) {
      field.value = value;
      field.dispatchEvent(new InputEvent('input', { bubbles: true }));
    }
  }
  field.setSelectionRange(start, end);
}

/** The cursor at the start of a line, and that line in sight. */
export function goToLine(field, line) {
  const at = field.value.split('\n').slice(0, line).join('\n').length + (line ? 1 : 0);
  // The browser scrolls to the cursor when the field gets the focus.
  field.blur();
  field.setSelectionRange(at, at);
  field.focus();
}
