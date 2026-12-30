<script>
  let {
    key = '',
    subtle = false,
    class: className = '',
    children,
  } = $props();
</script>

<kbd class="ow-keycap {subtle === 'on-accent' ? 'on-accent' : subtle ? 'subtle' : ''} {className}">
  {#if children}
    {@render children()}
  {:else}
    {key}
  {/if}
</kbd>

<style>
  .ow-keycap {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 20px;
    min-height: 20px;
    padding: 0 var(--sp-1);
    border-radius: var(--r-sm);
    border: 1px solid var(--line-strong);
    background: var(--surface-1);
    color: var(--text-2);
    font-family: var(--font-ui);
    font-size: var(--text-xs);
    line-height: 1;
    font-weight: 400;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    flex-shrink: 0;
  }

  .ow-keycap.subtle {
    border-color: var(--line-strong);
    background: transparent;
    color: inherit;
  }

  .ow-keycap.on-accent {
    border-color: currentColor;
    background: transparent;
    color: var(--on-accent);
  }
</style>
