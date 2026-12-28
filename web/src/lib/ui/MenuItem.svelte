<script>
  import { mdiCheck } from '@mdi/js';
  import Icon from '../../components/Icon.svelte';
  import Keycap from './Keycap.svelte';

  /**
   * MenuItem — one action in a Menu. `checked` (true or false) keeps room for a tick: a setting
   * that is on or off, or with `radio` one of a few choices. Beside an icon the tick is at the end
   * of the row. With `href` it is a link.
   */
  let {
    icon = '',
    keycap = '',
    checked = undefined,
    radio = false,
    danger = false,
    disabled = false,
    href = undefined,
    class: className = '',
    children,
    ...rest
  } = $props();

  const toggles = $derived(checked !== undefined);
  const cls = $derived(`ow-menu-item ${danger ? 'danger' : ''} ${className}`);
</script>

{#snippet tick(cls)}<span class={cls}>{#if checked}<Icon path={mdiCheck} size={15} />{/if}</span>{/snippet}

{#snippet inner()}
  {#if toggles && !icon}{@render tick('ow-menu-check')}{/if}
  {#if icon}<span class="ow-menu-icon"><Icon path={icon} size={16} /></span>{/if}
  <span class="ow-menu-text">{@render children?.()}</span>
  {#if toggles && icon}{@render tick('ow-menu-check end')}{/if}
  {#if keycap}<Keycap key={keycap} />{/if}
{/snippet}

{#if href}
  <a class={cls} role="menuitem" {href} {...rest}>{@render inner()}</a>
{:else}
  <button
    type="button"
    class={cls}
    role={toggles ? (radio ? 'menuitemradio' : 'menuitemcheckbox') : 'menuitem'}
    aria-checked={toggles ? !!checked : undefined}
    {disabled}
    {...rest}
  >{@render inner()}</button>
{/if}

<style>
  .ow-menu-item {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
    min-height: 30px;
    padding: 0 10px;
    border: 0;
    border-radius: var(--r-xs);
    background: transparent;
    color: var(--text-1);
    font-size: var(--text-sm);
    line-height: var(--lh-sm);
    text-align: left;
    text-decoration: none;
    cursor: pointer;
  }
  .ow-menu-item:hover:not(:disabled),
  .ow-menu-item:focus-visible {
    background: var(--surface-3);
  }
  .ow-menu-item:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  .ow-menu-item.danger {
    color: #fca5a5;
  }
  .ow-menu-item.danger:hover:not(:disabled),
  .ow-menu-item.danger:focus-visible {
    background: var(--live-tint);
    color: #fecaca;
  }
  .ow-menu-item:disabled {
    opacity: 0.4;
    cursor: not-allowed;
  }
  .ow-menu-text {
    flex: 1;
    white-space: nowrap;
  }
  .ow-menu-item :global(.ow-keycap) {
    margin-left: 12px;
    margin-right: -4px;
  }
  .ow-menu-check {
    display: inline-flex;
    width: 15px;
    height: 15px;
    margin-left: -3px;
    flex-shrink: 0;
    color: var(--accent-hover);
  }
  .ow-menu-check.end {
    margin: 0 -3px 0 4px;
  }
  .ow-menu-icon {
    display: inline-flex;
    flex-shrink: 0;
    margin-left: -2px;
    color: var(--text-2);
  }
  .danger .ow-menu-icon {
    color: inherit;
  }
</style>
