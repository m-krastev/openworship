<script>
  import Button from './Button.svelte';

  /**
   * Toast — non-blocking status or Undo bar.
   * tone: 'neutral' | 'ok' | 'warn' | 'live'
   */
  let {
    message = '',
    tone = 'neutral',
    actionLabel = '',
    onAction = undefined,
    floating = false,
    class: className = '',
  } = $props();
</script>

<div
  class="ow-toast tone-{tone} {floating ? 'is-floating' : ''} {className}"
  role="status"
  aria-live="polite"
>
  <span class="ow-toast-dot" aria-hidden="true"></span>
  <span class="ow-toast-msg">{message}</span>
  {#if actionLabel && onAction}
    <Button variant="secondary" size="sm" onclick={onAction}>{actionLabel}</Button>
  {/if}
</div>

<style>
  .ow-toast {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-3);
    min-height: 40px;
    padding: var(--sp-1) var(--sp-3);
    background: var(--surface-2);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-md);
    box-shadow: var(--shadow-overlay);
    color: var(--text-1);
    font-size: var(--text-md);
  }

  .ow-toast.is-floating {
    position: fixed;
    left: 50%;
    bottom: var(--sp-4);
    transform: translateX(-50%);
    z-index: var(--z-toast);
  }

  .ow-toast-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--accent);
    flex-shrink: 0;
  }

  .ow-toast.tone-ok .ow-toast-dot {
    background: var(--ok);
  }
  .ow-toast.tone-warn .ow-toast-dot {
    background: var(--warn);
  }
  .ow-toast.tone-live .ow-toast-dot {
    background: var(--live);
  }

  .ow-toast-msg {
    line-height: var(--lh-md);
  }
</style>
