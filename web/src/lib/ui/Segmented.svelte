<script>
  import Icon from '../../components/Icon.svelte';

  /**
   * Segmented — a few choices side by side, one of them on.
   * items: Array<{ value: string, label?: string, icon?: string, title?: string, disabled?: boolean }>
   *
   * Plain buttons on purpose, not bits-ui Tabs: Tabs takes the arrow keys while it has the focus,
   * and in the console the arrows (and a presentation clicker) must keep moving the slides.
   */
  let {
    value = $bindable(''),
    items = [],
    size = 'sm',
    fullWidth = false,
    ariaLabel = undefined,
    onValueChange = undefined,
    class: className = '',
  } = $props();

  function pick(v) {
    if (v === value) return;
    value = v;
    onValueChange?.(v);
  }
</script>

<div class="ow-seg sz-{size} {fullWidth ? 'full' : ''} {className}" role="group" aria-label={ariaLabel}>
  {#each items as item (item.value)}
    <button
      type="button"
      class="ow-seg-btn"
      class:on={value === item.value}
      aria-pressed={value === item.value}
      aria-label={item.label ? undefined : item.title}
      title={item.title}
      disabled={item.disabled}
      onclick={() => pick(item.value)}
    >
      {#if item.icon}<Icon path={item.icon} size={16} />{/if}
      {#if item.label}<span>{item.label}</span>{/if}
    </button>
  {/each}
</div>

<style>
  .ow-seg {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
    padding: var(--sp-1);
    border-radius: var(--r-sm);
    background: var(--bg);
    border: 1px solid var(--line);
    flex-shrink: 0;
  }
  .ow-seg.full {
    display: flex;
  }
  .ow-seg.full .ow-seg-btn {
    flex: 1 1 auto;
  }
  .ow-seg-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 0;
    min-height: 24px;
    padding: 0 var(--sp-2);
    border: 0;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--text-2);
    font-size: var(--text-md);
    font-weight: 400;
    white-space: nowrap;
    transition: background var(--t-fast), color var(--t-fast);
  }
  .ow-seg-btn span {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .ow-seg.sz-xs .ow-seg-btn {
    min-height: 20px;
    padding: 0 var(--sp-2);
    font-size: var(--text-xs);
  }
  /* Long words in a narrow panel: two rows with a larger text (Settings > General). */
  .ow-seg.tight {
    flex-wrap: wrap;
  }
  .ow-seg.tight .ow-seg-btn {
    padding: 0 var(--sp-1);
    font-size: var(--text-xs);
  }
  .ow-seg.sz-md .ow-seg-btn {
    min-height: 32px;
    font-size: var(--text-md);
  }
  .ow-seg-btn:hover:not(:disabled):not(.on) {
    color: var(--text-1);
    background: var(--surface-2);
  }
  .ow-seg-btn.on {
    background: var(--surface-3);
    color: var(--text-1);
  }
  .ow-seg-btn:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
</style>
