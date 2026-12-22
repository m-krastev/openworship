<script>
  import Icon from '../../components/Icon.svelte';

  /**
   * EmptyState — one plain sentence + recovery action(s). Never raw file paths.
   */
  let {
    icon = '',
    title = '',
    message = '',
    class: className = '',
    actions = undefined,
  } = $props();
</script>

<div class="ow-empty {className}">
  {#if icon}
    <div class="ow-empty-icon" aria-hidden="true">
      <Icon path={icon} size={22} />
    </div>
  {/if}
  {#if title}
    <p class="ow-empty-title">{title}</p>
  {/if}
  {#if message}
    <p class="ow-empty-msg">{message}</p>
  {/if}
  {#if actions}
    <div class="ow-empty-actions">
      {@render actions()}
    </div>
  {/if}
</div>

<style>
  .ow-empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    text-align: center;
    gap: var(--sp-2);
    padding: var(--sp-6) var(--sp-4);
    color: var(--text-2);
  }

  .ow-empty-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 38px;
    height: 38px;
    border-radius: var(--r-md);
    background: var(--surface-2);
    color: var(--text-3);
    margin-bottom: var(--sp-1);
  }

  .ow-empty-title {
    margin: 0;
    font-size: var(--text-md);
    line-height: var(--lh-md);
    font-weight: 600;
    color: var(--text-1);
  }

  .ow-empty-msg {
    margin: 0;
    max-width: 34ch;
    font-size: var(--text-sm);
    line-height: var(--lh-sm);
    color: var(--text-2);
  }

  .ow-empty-actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: var(--sp-2);
    margin-top: var(--sp-2);
  }
</style>
