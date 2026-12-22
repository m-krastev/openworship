<script>
  import Menu from './Menu.svelte';

  /** Popover — a small panel beside its button (a picker, a few settings) that blocks nothing. */
  let { open = $bindable(false), trigger, align = 'end', width = '260px', label = undefined, children } = $props();
</script>

<Menu bind:open {trigger} {align} {label} role="group" class="ow-popover" style="width: {width};">
  <div class="ow-popover-body">{@render children?.()}</div>
</Menu>

<style>
  .ow-popover-body {
    padding: var(--sp-2);
  }
</style>
