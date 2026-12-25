// Questions before something is lost: our own window (lib/ui/Ask.svelte) instead of the browser's
// OK / Cancel, with buttons that say what they do. Control and Remote each show one <Ask>.
import { writable } from 'svelte/store';

/** The open question: { text, yes, no, danger, answer } | null. */
export const question = writable(null);

let pending = null;

/**
 * Ask, and wait for the answer: true for the button named `yes`; false for the other one, Escape
 * or ×. What the question is about can change before the answer comes (another console, a phone):
 * look things up again by id afterwards, never by their place in a list.
 */
export function ask(text, yes, { no = '', danger = true } = {}) {
  pending?.(false); // one question at a time; the newer one wins
  return new Promise((resolve) => {
    const answer = (value) => {
      if (pending !== answer) return;
      pending = null;
      question.set(null);
      resolve(value);
    };
    pending = answer;
    question.set({ text, yes, no, danger, answer });
  });
}
