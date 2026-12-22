<script>
  import Icon from '../../components/Icon.svelte';
  import Keycap from './Keycap.svelte';

  /**
   * Button — 4 variants: 'primary' | 'secondary' | 'ghost' | 'danger'
   * Sizes: 'xs' (inside a list row) | 'sm' | 'md' | 'lg'.
   * Optional active/warn state for output controls (e.g. Black / Theme / Desktop).
   */
  let {
    variant = 'secondary',
    size = 'md',
    type = 'button',
    icon = '',
    keycap = '',
    iconOnly = false,
    active = false,
    activeTone = 'accent',
    disabled = false,
    loading = false,
    fullWidth = false,
    title = undefined,
    ariaLabel = undefined,
    class: className = '',
    onclick = undefined,
    children,
    ...rest
  } = $props();

  const iconSize = $derived(size === 'lg' ? 18 : 16);
</script>

<button
  {type}
  class="ow-btn var-{variant} sz-{size} {iconOnly ? 'icon-only' : ''} {active ? `is-active tone-${activeTone}` : ''} {fullWidth ? 'full' : ''} {className}"
  disabled={disabled || loading}
  aria-busy={loading || undefined}
  aria-label={ariaLabel}
  aria-pressed={active ? true : undefined}
  {title}
  {onclick}
  {...rest}
>
  {#if loading}
    <span class="ow-spinner" aria-hidden="true"></span>
  {:else if icon}
    <Icon path={icon} size={iconSize} />
  {/if}
  {#if children}
    <span class="ow-btn-label">{@render children()}</span>
  {/if}
  {#if keycap}
    <Keycap key={keycap} subtle={variant === 'primary' ? 'on-accent' : active} />
  {/if}
</button>

<style>
  .ow-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: var(--sp-2);
    border-radius: var(--r-sm);
    border: 1px solid transparent;
    font-weight: 500;
    line-height: 1;
    white-space: nowrap;
    user-select: none;
    transition: background var(--t-fast), border-color var(--t-fast), color var(--t-fast);
  }

  .ow-btn.full {
    width: 100%;
  }
  /* A keycap goes to the far end; without one the label stays in the middle. */
  .ow-btn.full :global(.ow-keycap) {
    margin-left: auto;
  }

  .ow-btn.sz-xs {
    height: 26px;
    padding: 0 var(--sp-2);
    font-size: var(--text-xs);
  }
  .ow-btn.sz-sm {
    height: var(--h-sm);
    padding: 0 var(--sp-3);
    font-size: var(--text-sm);
  }
  .ow-btn.sz-md {
    height: var(--h-md);
    padding: 0 var(--sp-3);
    font-size: var(--text-md);
  }
  .ow-btn.sz-lg {
    height: var(--h-lg);
    padding: 0 var(--sp-4);
    font-size: var(--text-md);
  }

  .ow-btn.icon-only.sz-sm {
    width: var(--h-sm);
    padding: 0;
  }
  .ow-btn.icon-only.sz-md {
    width: var(--h-md);
    padding: 0;
  }
  .ow-btn.icon-only.sz-lg {
    width: var(--h-lg);
    padding: 0;
  }

  .ow-btn-label {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* Primary: one per region */
  .ow-btn.var-primary {
    background: var(--accent);
    color: #0b1220;
    font-weight: 600;
  }
  .ow-btn.var-primary:hover:not(:disabled) {
    background: var(--accent-hover);
  }
  .ow-btn.var-primary:active:not(:disabled) {
    background: #3d7cf0;
  }

  /* Secondary */
  .ow-btn.var-secondary {
    background: var(--surface-2);
    border-color: var(--line-strong);
    color: var(--text-1);
  }
  .ow-btn.var-secondary:hover:not(:disabled) {
    background: var(--surface-3);
    border-color: #52525f;
  }
  .ow-btn.var-secondary:active:not(:disabled) {
    background: #32323a;
  }

  /* Ghost: toolbars and headers */
  .ow-btn.var-ghost {
    background: transparent;
    color: var(--text-2);
  }
  .ow-btn.var-ghost:hover:not(:disabled) {
    background: var(--surface-2);
    color: var(--text-1);
  }
  .ow-btn.var-ghost:active:not(:disabled) {
    background: var(--surface-3);
  }

  /* Danger: destructive actions in dialogs */
  .ow-btn.var-danger {
    background: transparent;
    border-color: var(--live-line);
    color: #fca5a5;
  }
  .ow-btn.var-danger:hover:not(:disabled) {
    background: var(--live-tint);
    border-color: var(--live);
    color: #fecaca;
  }
  .ow-btn.var-danger:active:not(:disabled) {
    background: rgba(239, 68, 68, 0.24);
  }

  /* Pressed / toggled state (e.g. output modes) */
  .ow-btn.is-active.tone-accent {
    background: var(--accent-tint);
    border-color: var(--accent);
    color: var(--text-1);
  }
  .ow-btn.is-active.tone-live {
    background: var(--live-tint);
    border-color: var(--live);
    color: #fecaca;
  }
  .ow-btn.is-active.tone-warn {
    background: var(--warn-tint);
    border-color: var(--warn);
    color: #fde68a;
  }

  .ow-btn:disabled {
    opacity: 0.54;
    cursor: not-allowed;
  }

  .ow-btn[aria-busy='true'] {
    opacity: 0.82;
    cursor: progress;
  }

  .ow-spinner {
    width: 14px;
    height: 14px;
    border: 2px solid currentColor;
    border-right-color: transparent;
    border-radius: 50%;
    animation: ow-spin 650ms linear infinite;
    flex-shrink: 0;
  }

  @keyframes ow-spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
