<script>
  // Show layout: the item picked in the library (or dropped here), under the service slides.
  // A click picks a slide, a double click or Enter sends it live.
  import { api } from '../../lib/api.js';
  import * as icons from '../../lib/icons.js';
  import { fitToolbar } from '../../lib/console/fitToolbar.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Icon from '../Icon.svelte';
  import MediaMarks from '../MediaMarks.svelte';
  import SlideGrid from '../SlideGrid.svelte';
  import PreviewActions from './PreviewActions.svelte';
  import PreviewMonitor from './PreviewMonitor.svelte';
  import WebPageControls from './WebPageControls.svelte';

  const { t, server, show, drag, dialogs } = useConsole();
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<section
  class="panel show-preview"
  class:drop-active={drag.target === 'preview'}
  aria-label={t('preview')}
  ondragover={(e) => drag.allow(e, 'preview')}
  ondragleave={() => { if (drag.target === 'preview') drag.target = null; }}
  ondrop={drag.dropOnPreview}
>
  <div class="deck-toolbar show-preview-bar" {@attach fitToolbar}>
    <div class="row-gap deck-title">
      <span class="pane-name">{t('preview')}</span>
      {#if server.preview?.item}<strong title={server.preview.item.title}>{server.preview.item.title}</strong>{/if}
      <MediaMarks item={server.preview?.item} {t} />
    </div>
    <div class="row-gap">
      <PreviewActions labelled />
      <button class="icon-btn pv-close" title={t('show_preview_close')} aria-label={t('show_preview_close')} onclick={show.closePreview}>
        <Icon path={icons.mdiClose} size={16} />
      </button>
    </div>
  </div>
  {#if server.webPreview && server.webPreview.state !== 'failed'}
    <div class="show-web">
      <PreviewMonitor />
      <WebPageControls of="preview" />
    </div>
  {:else}
  {#if server.preview?.item}<div class="show-private">{t('show_preview_private')}</div>{/if}
  <SlideGrid
    strip
    item={server.preview?.item}
    index={server.preview?.slide_index ?? 0}
    theme={server.previewTheme}
    size={show.cardSize}
    large={show.textCards}
    navigate
    hint={t('slide_row_hint_layout')}
    emptyText={t('empty_preview')}
    onselect={(idx) => api.setPreviewSlide(idx)}
    onactivate={(idx) => api.setLive(server.preview.item, idx)}
    oncardmenu={dialogs.previewSlideMenu}
    marked={(idx) => server.slideHasLayout(server.preview?.item, idx)}
    markHint={t('le_has_layout')}
    notes={server.previewNotes}
  />
  {/if}
</section>

<style>
  @import './console.css';

  .show-preview {
    min-width: 0;
  }
  .show-preview.drop-active {
    border-color: var(--accent);
  }
  /* The page as large as it fits, its buttons beside it. */
  .show-web {
    flex: 1;
    min-height: 0;
    display: flex;
    background: var(--bg);
  }
  .show-web > :global(.monitor-wrap) {
    flex: 1;
    min-width: 0;
    margin: var(--sp-2) 0 var(--sp-2) var(--sp-2);
    padding: 0;
    container-type: size;
  }
  .show-web :global(.monitor-box) {
    width: min(100cqw, 100cqh * 16 / 9);
  }
  .show-web > :global(.web-controls) {
    width: 176px;
    padding: var(--sp-2);
    overflow-y: auto;
  }
  .show-web :global(.web-words) {
    grid-template-columns: 1fr;
  }
  .show-web :global(.web-tools) {
    flex-wrap: wrap;
  }
  /* The same cards as above, where one click is enough: here it takes two. */
  .show-private {
    flex-shrink: 0;
    padding: var(--sp-1) var(--sp-3) 0;
    background: var(--bg);
    font-size: var(--text-xs);
    color: var(--text-2);
  }
</style>
