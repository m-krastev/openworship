<script>
  import Icon from '../../components/Icon.svelte';

  let {
    id = undefined,
    label = '',
    hint = '',
    error = '',
    value = $bindable(''),
    placeholder = '',
    type = 'text',
    size = 'md',
    icon = '',
    disabled = false,
    readonly = false,
    autocomplete = 'off',
    class: className = '',
    trailing = undefined,
    oninput = undefined,
    onkeydown = undefined,
    ...rest
  } = $props();

  const fallbackId = `ow-field-${Math.random().toString(36).slice(2, 8)}`;
  const fieldId = $derived(id || fallbackId);
</script>

<div class="ow-field {error ? 'has-error' : ''} {disabled ? 'is-disabled' : ''} {className}">
  {#if label}
    <label class="ow-field-label" for={fieldId}>{label}</label>
  {/if}
  <div class="ow-field-box sz-{size}">
    {#if icon}
      <span class="ow-field-icon" aria-hidden="true">
        <Icon path={icon} size={16} />
      </span>
    {/if}
    <input
      id={fieldId}
      {type}
      bind:value
      {placeholder}
      {disabled}
      {readonly}
      {autocomplete}
      aria-invalid={error ? true : undefined}
      aria-describedby={error ? `${fieldId}-err` : hint ? `${fieldId}-hint` : undefined}
      {oninput}
      {onkeydown}
      {...rest}
    />
    {#if trailing}
      <div class="ow-field-trailing">
        {@render trailing()}
      </div>
    {/if}
  </div>
  {#if error}
    <p class="ow-field-msg is-error" id="{fieldId}-err">{error}</p>
  {:else if hint}
    <p class="ow-field-msg" id="{fieldId}-hint">{hint}</p>
  {/if}
</div>

<style>
  .ow-field {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    min-width: 0;
  }

  .ow-field-label {
    font-size: var(--text-md);
    line-height: var(--lh-md);
    font-weight: 400;
    color: var(--text-2);
  }

  .ow-field-box {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    background: var(--surface-2);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    padding: 0 var(--sp-3);
    transition: border-color var(--t-fast), background var(--t-fast);
  }

  .ow-field-box.sz-sm {
    height: var(--h-sm);
    padding: 0 var(--sp-2);
  }
  .ow-field-box.sz-md {
    height: var(--h-md);
  }

  .ow-field-box:focus-within {
    border-color: var(--accent);
    outline: 2px solid var(--accent-tint);
    outline-offset: 0;
  }

  .ow-field.has-error .ow-field-box {
    border-color: var(--live);
  }

  .ow-field.is-disabled .ow-field-box {
    opacity: 0.5;
    cursor: not-allowed;
  }

  .ow-field-icon {
    display: inline-flex;
    color: var(--text-3);
    flex-shrink: 0;
  }

  input {
    flex: 1;
    min-width: 0;
    height: 100%;
    background: transparent;
    border: 0;
    outline: none;
    color: var(--text-1);
    font-size: var(--text-md);
  }

  input::placeholder {
    color: var(--text-3);
  }

  .ow-field-trailing {
    display: inline-flex;
    align-items: center;
    flex-shrink: 0;
  }

  .ow-field-msg {
    margin: 0;
    font-size: var(--text-xs);
    line-height: var(--lh-xs);
    color: var(--text-2);
  }

  .ow-field-msg.is-error {
    color: var(--live-text);
  }
</style>
