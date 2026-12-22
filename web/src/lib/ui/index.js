export { default as Button } from './Button.svelte';
export { default as Chip } from './Chip.svelte';
export { default as Dialog } from './Dialog.svelte';
export { default as EmptyState } from './EmptyState.svelte';
export { default as Field } from './Field.svelte';
export { default as Keycap } from './Keycap.svelte';
export { default as Menu } from './Menu.svelte';
export { default as Popover } from './Popover.svelte';
export { default as Segmented } from './Segmented.svelte';
export { default as Switch } from './Switch.svelte';
export { default as Toast } from './Toast.svelte';

/**
 * Returns true whenever any portalled bits-ui overlay (Dialog, Menu, Popover) is mounted.
 * Global console shortcuts should ignore single-key presses while this returns true.
 */
export function hasOpenOverlay() {
  if (typeof document === 'undefined') return false;
  return Boolean(document.querySelector('[data-ow-overlay="true"]'));
}
