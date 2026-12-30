<script>
  import { tick } from 'svelte';
  import { mdiChevronRight } from '@mdi/js';
  import Icon from '../../components/Icon.svelte';

  /** SubMenu — an entry of a Menu that opens more entries beside it: on hover, a click or →. */
  let { label = '', icon = '', children } = $props();

  let open = $state(false);
  let host = $state(null);

  // To the left or higher where there is no room: the service stands at the right edge.
  function place(node) {
    const r = node.getBoundingClientRect();
    if (r.right > window.innerWidth - 8 && host.getBoundingClientRect().left > r.width + 8) {
      node.style.left = 'auto';
      node.style.right = '100%';
    }
    const below = r.bottom - (window.innerHeight - 8);
    if (below > 0) node.style.top = `${-5 - below}px`;
  }

  async function onkeydown(e) {
    const onTrigger = e.target === host.firstElementChild;
    if (onTrigger && (e.key === 'ArrowRight' || e.key === 'Enter' || e.key === ' ')) {
      e.preventDefault();
      e.stopPropagation();
      open = true;
      await tick();
      host.querySelector('.submenu [role^="menuitem"]:not(:disabled)')?.focus();
    } else if (!onTrigger && e.key === 'ArrowLeft') {
      e.preventDefault();
      e.stopPropagation();
      host.firstElementChild.focus();
      open = false;
    }
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="sub-host" bind:this={host} onpointerenter={() => (open = true)} onpointerleave={() => (open = false)} {onkeydown}>
  <button type="button" class="sub-trigger" role="menuitem" aria-haspopup="menu" aria-expanded={open} onclick={() => (open = true)}>
    {#if icon}<span class="sub-icon"><Icon path={icon} size={16} /></span>{/if}<span class="sub-text">{label}</span><Icon path={mdiChevronRight} size={16} />
  </button>
  {#if open}
    <div class="submenu" role="menu" aria-label={label} {@attach place}>{@render children?.()}</div>
  {/if}
</div>

<style>
  .sub-host {
    position: relative;
    display: flex;
    flex-direction: column;
  }
  .sub-trigger {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-height: 32px;
    padding: 0 var(--sp-2) 0 var(--sp-3);
    border: 0;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--text-1);
    font-size: var(--text-md);
    text-align: left;
  }
  .sub-text {
    flex: 1;
  }
  .sub-icon {
    display: inline-flex;
    margin-left: calc(-1 * var(--sp-1));
    color: var(--text-2);
  }
  .sub-trigger:hover,
  .sub-trigger:focus-visible,
  .sub-trigger[aria-expanded='true'] {
    background: var(--surface-3);
  }
  .sub-trigger:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  .submenu {
    position: absolute;
    top: -5px;
    left: 100%;
    display: flex;
    flex-direction: column;
    min-width: 160px;
    padding: var(--sp-1);
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-md);
    box-shadow: var(--shadow-overlay);
  }
  .submenu:has(> :global(.ow-menu-item > .ow-menu-check)) > :global(.ow-menu-item:not(:has(> .ow-menu-check))) {
    padding-left: var(--sp-8);
  }
</style>
