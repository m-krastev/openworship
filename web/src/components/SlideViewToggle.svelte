<script>
  // List / Grid switch (and the card size while the grid shows) in the header of the
  // console's Preview and Live panels. Each panel remembers its own choice in localStorage.
  import { mdiFormatListBulleted, mdiViewGridOutline } from '@mdi/js';
  import Segmented from '../lib/ui/Segmented.svelte';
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
    <!-- Letters, not words: the panel is only ~300 px wide at 1280. -->
    <Segmented
      size="xs"
      ariaLabel={t('slides_card_size')}
      value={size}
      items={GRID_SIZES.map((s) => ({ value: s, label: t(`slides_size_${s}_short`), title: t(`slides_size_${s}`) }))}
      onValueChange={setSize}
    />
  {/if}
  <Segmented
    size="xs"
    value={view}
    items={[
      { value: 'list', icon: mdiFormatListBulleted, title: t('slides_view_list') },
      { value: 'grid', icon: mdiViewGridOutline, title: t('slides_view_grid') }
    ]}
    onValueChange={setView}
  />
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
</style>
