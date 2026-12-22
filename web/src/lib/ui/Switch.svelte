<script>
  import { Switch as BitsSwitch } from 'bits-ui';

  let {
    id = undefined,
    checked = $bindable(false),
    label = '',
    description = '',
    disabled = false,
    onCheckedChange = undefined,
    class: className = '',
  } = $props();

  const fallbackId = `ow-sw-${Math.random().toString(36).slice(2, 8)}`;
  const switchId = $derived(id || fallbackId);
</script>

<div class="ow-switch-row {disabled ? 'is-disabled' : ''} {className}">
  {#if label || description}
    <div class="ow-switch-copy">
      {#if label}
        <label class="ow-switch-label" for={switchId}>{label}</label>
      {/if}
      {#if description}
        <span class="ow-switch-desc">{description}</span>
      {/if}
    </div>
  {/if}
  <BitsSwitch.Root
    id={switchId}
    bind:checked
    {disabled}
    {onCheckedChange}
    class="ow-switch-track"
  >
    <BitsSwitch.Thumb class="ow-switch-thumb" />
  </BitsSwitch.Root>
</div>

<style>
  .ow-switch-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
    min-height: var(--h-sm);
  }

  .ow-switch-row.is-disabled {
    opacity: 0.5;
  }

  .ow-switch-copy {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .ow-switch-label {
    font-size: var(--text-md);
    line-height: var(--lh-md);
    color: var(--text-1);
    cursor: pointer;
  }

  .ow-switch-row.is-disabled .ow-switch-label {
    cursor: not-allowed;
  }

  .ow-switch-desc {
    font-size: var(--text-xs);
    line-height: var(--lh-xs);
    color: var(--text-2);
  }

  :global(.ow-switch-track) {
    position: relative;
    display: inline-flex;
    align-items: center;
    width: 38px;
    height: 22px;
    padding: 2px;
    border-radius: 999px;
    border: 1px solid var(--line-strong);
    background: var(--surface-3);
    cursor: pointer;
    flex-shrink: 0;
    transition: background var(--t-fast), border-color var(--t-fast);
  }

  :global(.ow-switch-track[data-state='checked']) {
    background: var(--accent);
    border-color: var(--accent);
  }

  :global(.ow-switch-track[data-disabled]) {
    cursor: not-allowed;
  }

  :global(.ow-switch-thumb) {
    display: block;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--text-1);
    transition: transform var(--t-fast);
    transform: translateX(0);
  }

  :global(.ow-switch-thumb[data-state='checked']) {
    transform: translateX(16px);
    background: #0b1220;
  }
</style>
