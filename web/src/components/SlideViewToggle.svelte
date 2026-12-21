<script>
  // List / Grid switch (and the card size while the grid shows) in the header of the
  // console's Preview and Live panels. Each panel remembers its own choice in localStorage.
  import { mdiFormatListBulleted, mdiViewGridOutline } from '@mdi/js';
  import Icon from './Icon.svelte';
  import { tr } from '../lib/i18n.js';
  import { GRID_SIZES, saveSlidePref } from '../lib/slideGrid.js';

  let { panel, view = $bindable('list'), size = $bindable('m'), lang = 'en' } = $props();
  const t = (key) => tr(lang, key);

  function setView(v) {
    view = v;
    saveSlidePref(panel, 'view', v);
  }
  function setSize(s) {
    size = s;
    saveSlidePref(panel, 'size', s);
  }
</script>

<div class="svt" role="group" aria-label={t('slides_view')}>
  {#if view === 'grid'}
    <div class="seg sizes" role="group" aria-label={t('slides_card_size')}>
      {#each GRID_SIZES as s}
        <button
          type="button"
          class:on={size === s}
          aria-pressed={size === s}
          aria-label={t(`slides_size_${s}`)}
          title={t(`slides_size_${s}`)}
          onclick={() => setSize(s)}
        >{t(`slides_size_${s}_short`)}</button>
      {/each}
    </div>
  {/if}
  <div class="seg">
    <button
      type="button"
      class:on={view === 'list'}
      aria-pressed={view === 'list'}
      aria-label={t('slides_view_list')}
      title={t('slides_view_list')}
      onclick={() => setView('list')}
    ><Icon path={mdiFormatListBulleted} size={15} /></button>
    <button
      type="button"
      class:on={view === 'grid'}
      aria-pressed={view === 'grid'}
      aria-label={t('slides_view_grid')}
      title={t('slides_view_grid')}
      onclick={() => setView('grid')}
    ><Icon path={mdiViewGridOutline} size={15} /></button>
  </div>
</div>

<style>
  .svt {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
    /* Keep the panel header as tall as it was with just the title. */
    margin: -3px 0;
  }
  .seg {
    display: inline-flex;
    border: 1px solid var(--border);
    border-radius: 5px;
    overflow: hidden;
    background: var(--bg);
  }
  .seg button {
    background: transparent;
    border: none;
    color: var(--muted);
    height: 22px;
    min-width: 24px;
    padding: 0 5px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    font-size: 0.72rem;
    font-weight: 700;
    line-height: 1;
  }
  .seg button + button {
    border-left: 1px solid var(--border);
  }
  .seg button:hover {
    color: #fff;
    background: var(--panel-2);
  }
  .seg button.on {
    color: #93c5fd;
    background: rgba(59, 130, 246, 0.22);
  }
  .seg button:focus-visible {
    outline: 2px solid var(--accent-2);
    outline-offset: -2px;
  }
  .sizes button {
    min-width: 20px;
  }
</style>
