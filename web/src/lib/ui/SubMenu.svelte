<script>
  import { tick } from 'svelte';
  import { mdiChevronRight } from '@mdi/js';
  import Icon from '../../components/Icon.svelte';

  /** SubMenu — an entry of a Menu that opens more entries beside it: on hover, a click or →. */
  let { label = '', children } = $props();

  let open = $state(false);
  let host = $state(null);

  async function onkeydown(e) {
    const onTrigger = e.target === host.firstElementChild;
    if (onTrigger && (e.key === 'ArrowRight' || e.key === 'Enter' || e.key === ' ')) {
      e.preventDefault();
      e.stopPropagation();
      open = true;
      await tick();
      host.querySelector('.submenu [role^="menuitem"]')?.focus();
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
    <span>{label}</span><Icon path={mdiChevronRight} size={16} />
  </button>
  {#if open}
    <div class="submenu" role="menu" aria-label={label}>{@render children?.()}</div>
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
    justify-content: space-between;
    min-height: 30px;
    padding: 0 6px 0 10px;
    border: 0;
    border-radius: var(--r-xs);
    background: transparent;
    color: var(--text-1);
    font-size: var(--text-sm);
    text-align: left;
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
    padding: 4px;
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-md);
    box-shadow: var(--shadow-overlay);
  }
</style>
