<script>
  let {
    id = undefined,
    checked = $bindable(false),
    label = '',
    description = '',
    disabled = false,
    onCheckedChange = undefined,
    ariaLabel = undefined,
    class: className = '',
  } = $props();

  const uid = $props.id();
  const switchId = $derived(id || `${uid}-sw`);

  function toggle() {
    checked = !checked;
    onCheckedChange?.(checked);
  }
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
  <button
    type="button"
    id={switchId}
    class="ow-switch-track"
    role="switch"
    aria-checked={checked}
    aria-label={label ? undefined : ariaLabel}
    {disabled}
    onclick={toggle}
  ><span class="ow-switch-thumb"></span></button>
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
    gap: var(--sp-1);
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

  .ow-switch-track {
    position: relative;
    display: inline-flex;
    align-items: center;
    width: 38px;
    height: 24px;
    padding: var(--sp-1);
    border-radius: var(--r-full);
    border: 1px solid var(--line-strong);
    background: var(--surface-3);
    cursor: pointer;
    flex-shrink: 0;
    transition: background var(--t-fast), border-color var(--t-fast);
  }

  .ow-switch-track[aria-checked='true'] {
    background: var(--accent);
    border-color: var(--accent);
  }

  .ow-switch-track:disabled {
    cursor: not-allowed;
  }

  .ow-switch-thumb {
    display: block;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--text-1);
    transition: transform var(--t-fast);
    transform: translateX(0);
  }

  .ow-switch-track[aria-checked='true'] .ow-switch-thumb {
    transform: translateX(16px);
    background: var(--on-accent);
  }
</style>
