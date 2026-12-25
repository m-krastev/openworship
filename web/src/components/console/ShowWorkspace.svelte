<script>
  // Show layout: service plan | the whole service as slides | live output and controls.
  import { useConsole } from '../../lib/console/console.svelte.js';
  import ServicePane from './ServicePane.svelte';
  import SplitBar from './SplitBar.svelte';
  import LibraryPane from './LibraryPane.svelte';
  import ShowSlides from './ShowSlides.svelte';
  import ShowPreview from './ShowPreview.svelte';
  import ShowLive from './ShowLive.svelte';

  const { t, show } = useConsole();
</script>

<div class="workspace show-workspace">
  <!-- Left: the service on top, the library under it, with a bar between them to drag. -->
  <div class="show-left show-split" style="grid-template-rows: minmax(0, {(1 - show.split.library) * 100}fr) 8px minmax(0, {show.split.library * 100}fr);">
    <ServicePane />
    <SplitBar pane="library" label={t('show_split_library')} />
    <LibraryPane />
  </div>

  <!-- Middle: the whole service as slides, and under it the preview area for what was picked. -->
  <div
    class="show-mid show-split"
    style={show.previewOpen ? `grid-template-rows: minmax(0, ${(1 - show.split.preview) * 100}fr) 8px minmax(0, ${show.split.preview * 100}fr);` : ''}
  >
    <ShowSlides />

    {#if show.previewOpen}
      <SplitBar pane="preview" label={t('show_split_preview')} />
      <ShowPreview />
    {/if}
  </div>

  <ShowLive />
</div>

<style>
  @import './console.css';

  /* Show layout: service over the library | the whole service as slides over the preview |
     live output and controls. */
  .show-workspace {
    grid-template-columns: 280px minmax(0, 1fr) 340px;
  }
  @media (min-width: 1600px) {
    .show-workspace {
      grid-template-columns: 330px minmax(0, 1fr) 420px;
    }
  }
  .show-split {
    display: grid;
    grid-template-rows: minmax(0, 1fr);
    min-height: 0;
    min-width: 0;
  }
  @media (max-width: 1120px) {
    .show-workspace {
      grid-template-columns: minmax(0, 1fr);
    }
    .show-mid {
      height: 85vh;
    }
    .show-left {
      height: 90vh;
    }
  }
</style>
