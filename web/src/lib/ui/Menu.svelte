<script>
  import { DropdownMenu } from 'bits-ui';
  import Icon from '../../components/Icon.svelte';
  import Keycap from './Keycap.svelte';

  /**
   * Menu — portalled dropdown/overflow menu backed by bits-ui.
   * items: Array<
   *   | { separator: true }
   *   | { label: string, icon?: string, keycap?: string, danger?: boolean, disabled?: boolean, onSelect?: () => void }
   * >
   */
  let {
    open = $bindable(false),
    items = [],
    align = 'end',
    side = 'bottom',
    sideOffset = 6,
    trigger,
  } = $props();
</script>

<DropdownMenu.Root bind:open>
  <DropdownMenu.Trigger>
    {#snippet child({ props })}
      {@render trigger(props)}
    {/snippet}
  </DropdownMenu.Trigger>

  <DropdownMenu.Portal>
    <DropdownMenu.Content
      {align}
      {side}
      {sideOffset}
      class="ow-menu"
      data-ow-overlay="true"
    >
      {#each items as item, idx (item.separator ? `sep-${idx}` : item.label)}
        {#if item.separator}
          <DropdownMenu.Separator class="ow-menu-sep" />
        {:else}
          <DropdownMenu.Item
            disabled={item.disabled}
            onSelect={() => item.onSelect?.()}
            class="ow-menu-item {item.danger ? 'is-danger' : ''}"
          >
            <span class="ow-menu-left">
              {#if item.icon}
                <Icon path={item.icon} size={16} />
              {/if}
              <span>{item.label}</span>
            </span>
            {#if item.keycap}
              <Keycap key={item.keycap} />
            {/if}
          </DropdownMenu.Item>
        {/if}
      {/each}
    </DropdownMenu.Content>
  </DropdownMenu.Portal>
</DropdownMenu.Root>

<style>
  :global(.ow-menu) {
    z-index: var(--z-popover);
    min-width: 210px;
    padding: var(--sp-1);
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-md);
    box-shadow: var(--shadow-overlay);
    color: var(--text-1);
  }

  :global(.ow-menu-sep) {
    height: 1px;
    margin: var(--sp-1) 0;
    background: var(--line);
  }

  :global(.ow-menu-item) {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-4);
    min-height: var(--h-sm);
    padding: 0 var(--sp-2);
    border-radius: var(--r-xs);
    font-size: var(--text-sm);
    color: var(--text-1);
    cursor: pointer;
    user-select: none;
    outline: none;
    transition: background var(--t-fast), color var(--t-fast);
  }

  :global(.ow-menu-item[data-highlighted]) {
    background: var(--surface-2);
  }

  :global(.ow-menu-item.is-danger) {
    color: #fca5a5;
  }

  :global(.ow-menu-item.is-danger[data-highlighted]) {
    background: var(--live-tint);
    color: #fecaca;
  }

  :global(.ow-menu-item[data-disabled]) {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .ow-menu-left {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    min-width: 0;
  }
</style>
