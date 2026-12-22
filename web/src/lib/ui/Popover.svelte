<script>
  import { Popover as BitsPopover } from 'bits-ui';

  /**
   * Popover — portalled non-blocking panel (e.g. per-item Theme picker).
   */
  let {
    open = $bindable(false),
    align = 'end',
    side = 'bottom',
    sideOffset = 6,
    width = '280px',
    trigger,
    children,
  } = $props();
</script>

<BitsPopover.Root bind:open>
  <BitsPopover.Trigger>
    {#snippet child({ props })}
      {@render trigger(props)}
    {/snippet}
  </BitsPopover.Trigger>

  <BitsPopover.Portal>
    <BitsPopover.Content
      {align}
      {side}
      {sideOffset}
      class="ow-popover"
      style="--ow-pop-w: {width}"
      data-ow-overlay="true"
    >
      {@render children?.()}
    </BitsPopover.Content>
  </BitsPopover.Portal>
</BitsPopover.Root>

<style>
  :global(.ow-popover) {
    z-index: var(--z-popover);
    width: min(var(--ow-pop-w, 280px), calc(100vw - 24px));
    padding: var(--sp-3);
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-md);
    box-shadow: var(--shadow-overlay);
    color: var(--text-1);
  }
</style>
