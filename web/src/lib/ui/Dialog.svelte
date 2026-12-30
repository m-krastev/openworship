<script>
  import { untrack } from 'svelte';
  import { mdiClose } from '@mdi/js';
  import Icon from '../../components/Icon.svelte';
  import InfoButton from './InfoButton.svelte';
  import { dialogLayer } from './layer.js';

  /**
   * Dialog — a window over the console: title and ×, body, footer with the buttons.
   *
   * Escape and × ask to close: `onClose` when given (the owner then takes the dialog away),
   * otherwise `open` turns false. `onEscape` answers Escape differently (an open prompt inside goes
   * first; an editor asks about unsaved changes). Clicking outside does nothing unless
   * `closeOnOutsideClick`: an editor never loses its text to a stray click.
   *
   * The title says one thing, in a few words. What the window is for goes in `info`, behind an ⓘ;
   * which song or slide it is about, on its own line in the body.
   *
   * Drawn where it is used, not moved to the end of the page, so the owner's styles still reach
   * its content. Focus, Tab and Escape: layer.js.
   */
  const uid = $props.id();
  let {
    open = $bindable(false),
    title = '',
    description = '',
    info = '',
    infoLabel = 'Какво е това?',
    label = '',
    role = 'dialog',
    width = '520px',
    height = '',
    align = 'center',
    flush = false,
    closeLabel = 'Затвори',
    closeDisabled = false,
    hideClose = false,
    closeOnOutsideClick = false,
    onClose = undefined,
    onEscape = undefined,
    onBackdrop = undefined,
    panel = $bindable(null),
    class: className = '',
    head = undefined,
    footer = undefined,
    children,
    ...rest
  } = $props();

  function close() {
    if (closeDisabled) return;
    if (onClose) onClose();
    else open = false;
  }
  const escape = (e) => untrack(() => (onEscape ? onEscape(e) : close()));

  // Only a press that also started outside counts: dragging a text selection out doesn't close.
  let pressedOutside = false;
  function backdropDown(e) {
    pressedOutside = e.target === e.currentTarget;
    if (!pressedOutside) return;
    e.preventDefault(); // the focus stays in the dialog
    onBackdrop?.();
  }
  function backdropClick(e) {
    e.stopPropagation();
    if (closeOnOutsideClick && pressedOutside && e.target === e.currentTarget) close();
  }
</script>

{#if open}
  <div class="ow-dialog-backdrop {align === 'top' ? 'top' : ''}" role="presentation" onmousedown={backdropDown} onclick={backdropClick}>
    <div
      class="ow-dialog {className}"
      {role}
      aria-modal="true"
      aria-labelledby={title && !label ? `${uid}-t` : undefined}
      aria-label={label || undefined}
      aria-describedby={description ? `${uid}-d` : undefined}
      tabindex="-1"
      style:width="min({width}, 100%)"
      style:height={height ? `min(${height}, 100%)` : undefined}
      data-ow-overlay="true"
      bind:this={panel}
      {@attach dialogLayer(escape)}
      {...rest}
    >
      {#if title || head}
        <header class="ow-dialog-head">
          <div class="ow-dialog-titles">
            {#if title}
              <div class="ow-dialog-title-row">
                <h3 class="ow-dialog-title" id="{uid}-t" {title}>{title}</h3>
                {#if info}<InfoButton text={info} label={infoLabel} />{/if}
              </div>
            {/if}
            {#if description}<p class="ow-dialog-desc" id="{uid}-d">{description}</p>{/if}
          </div>
          {@render head?.()}
          {#if !hideClose}
            <button type="button" class="ow-dialog-close" aria-label={closeLabel} title={closeLabel} disabled={closeDisabled} onclick={close}>
              <Icon path={mdiClose} size={20} />
            </button>
          {/if}
        </header>
      {/if}

      <div class="ow-dialog-body {flush ? 'flush' : ''}">
        {@render children?.()}
      </div>

      {#if footer}
        <footer class="ow-dialog-foot">
          {@render footer()}
        </footer>
      {/if}
    </div>
  </div>
{/if}

<style>
  .ow-dialog-backdrop {
    position: fixed;
    inset: 0;
    z-index: var(--z-overlay);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: var(--sp-4);
    background: var(--scrim);
  }
  .ow-dialog-backdrop.top {
    align-items: flex-start;
    padding-top: 10vh;
  }

  .ow-dialog {
    position: relative;
    display: flex;
    flex-direction: column;
    max-height: 100%;
    overflow: hidden;
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-lg);
    box-shadow: var(--shadow-overlay);
    color: var(--text-1);
    font-size: var(--text-md);
    outline: none;
  }

  .ow-dialog-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
    flex-shrink: 0;
    padding: var(--sp-2) var(--sp-3) var(--sp-2) var(--sp-4);
    border-bottom: 1px solid var(--line);
  }
  .ow-dialog-titles {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    min-width: 0;
  }
  .ow-dialog-title-row {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
    min-width: 0;
  }
  .ow-dialog-title {
    margin: 0;
    font-size: var(--text-xl);
    line-height: var(--lh-xl);
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .ow-dialog-desc {
    margin: 0;
    font-size: var(--text-md);
    line-height: var(--lh-md);
    color: var(--text-2);
  }
  .ow-dialog-close {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: var(--h-sm);
    height: var(--h-sm);
    padding: 0;
    border: 0;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--text-2);
    cursor: pointer;
    flex-shrink: 0;
  }
  .ow-dialog-close:hover:not(:disabled) {
    background: var(--surface-2);
    color: var(--text-1);
  }
  .ow-dialog-close:disabled {
    opacity: var(--disabled);
    cursor: not-allowed;
  }

  .ow-dialog-body {
    display: flex;
    flex-direction: column;
    flex: 1 1 auto;
    gap: var(--sp-3);
    min-height: 0;
    padding: var(--sp-4);
    overflow-y: auto;
  }
  .ow-dialog-body > :global(p) {
    margin: 0;
  }
  /* The content brings its own padding and scrolling (tabs, lists beside a form). */
  .ow-dialog-body.flush {
    gap: 0;
    padding: 0;
    overflow: hidden;
  }

  .ow-dialog-foot {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: var(--sp-2);
    flex-shrink: 0;
    padding: var(--sp-2) var(--sp-4);
    border-top: 1px solid var(--line);
  }
  /* What stands at the left of the buttons: a message, or an action apart from them. */
  .ow-dialog-foot > :global(.foot-left) {
    margin-right: auto;
  }
</style>
