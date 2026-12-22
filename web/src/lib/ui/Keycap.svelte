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
    height: 20px;
    padding: 0 5px;
    border-radius: var(--r-xs);
    border: 1px solid var(--line-strong);
    background: var(--surface-1);
    color: var(--text-2);
    font-family: var(--font-ui);
    font-size: var(--text-xs);
    line-height: 1;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    flex-shrink: 0;
  }

  .ow-keycap.subtle {
    border-color: rgba(255, 255, 255, 0.22);
    background: rgba(0, 0, 0, 0.22);
    color: inherit;
  }

  .ow-keycap.on-accent {
    border-color: rgba(11, 18, 32, 0.28);
    background: rgba(11, 18, 32, 0.12);
    color: #0b1220;
  }
</style>
