<script>
  // The Preview's actions: Classic's Preview toolbar (icons) and Show's preview area
  // (Send live and Add to service with their labels).
  import { mdiFileDocumentEditOutline } from '@mdi/js';
  import { api } from '../../lib/api.js';
  import * as icons from '../../lib/icons.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Icon from '../Icon.svelte';

  let { labelled = false } = $props();
  const { t, server, custom, webPages, serviceList, dialogs, editors } = useConsole();
</script>

<!-- The Preview's actions: Classic's Preview toolbar (icons) and Show's preview area
     (Send live and Add to service with their labels). -->
{#if server.preview?.item}
  <button
    class="icon-btn"
    class:text-btn={labelled}
    class:pv-live={labelled}
    title={`${t('send_live')} (Enter)`}
    aria-label={labelled ? t('send_live') : undefined}
    onclick={() => api.previewToLive()}
  >
    {#if labelled}
      <span class="tb-icon"><Icon path={icons.mdiMonitor} size={16} /></span>
      <span class="tb-label">{t('show_pv_live')}</span>
    {:else}
      <Icon path={icons.mdiMonitor} size={16} />
    {/if}
  </button>
  <button
    class="icon-btn"
    class:text-btn={labelled}
    class:pv-add={labelled}
    title={t('add_to_service')}
    aria-label={labelled ? t('add_to_service') : undefined}
    onclick={() => serviceList.add(server.preview.item)}
  >
    {#if labelled}
      <span class="tb-icon"><Icon path={icons.mdiPlusCircleOutline} size={16} /></span>
      <span class="tb-label">{t('show_pv_add')}</span>
    {:else}
      <Icon path={icons.mdiPlusCircleOutline} size={16} />
    {/if}
  </button>
  {#if server.preview.item.kind === 'song' && server.preview.item.source_id}
    <button
      class="icon-btn"
      title={t('quick_edit_slide')}
      disabled={!server.previewSlide?.openlp_key}
      onclick={() => editors.openQuickEdit(server.preview.item, server.previewSlide)}
    ><Icon path={icons.mdiPencilOutline} size={16} /></button>
    <button class="icon-btn text-btn" title={t('edit_song')} aria-label={t('edit_song')} onclick={() => dialogs.openSongEditor(server.preview.item.source_id)}>
      <span class="tb-icon"><Icon path={mdiFileDocumentEditOutline} size={16} /></span>
      <span class="tb-label">{t('edit_song')}</span>
    </button>
  {:else if server.preview.item.kind === 'custom' && server.preview.item.source_id}
    <button class="icon-btn" title={t('edit_custom')} onclick={() => custom.edit(server.preview.item.source_id)}>
      <Icon path={icons.mdiPencilOutline} size={16} />
    </button>
  {:else if server.preview.item.kind === 'web'}
    <button class="icon-btn" title={t('web_edit')} onclick={() => webPages.edit(server.preview.item)}>
      <Icon path={icons.mdiPencilOutline} size={16} />
    </button>
  {/if}
{/if}

<style>
  @import './console.css';

  .icon-btn.text-btn {
    width: auto;
    padding: 0 8px;
    white-space: nowrap;
    font-size: var(--text-xs);
  }
  .text-btn .tb-icon {
    display: none;
  }
  :global(.deck-toolbar.tight) .icon-btn.text-btn {
    width: auto;
    padding: 0 6px;
  }
  :global(.deck-toolbar.icons-only) .icon-btn.text-btn {
    width: 26px;
    padding: 0;
  }
  :global(.deck-toolbar.icons-only) .tb-icon {
    display: inline-flex;
  }
  :global(.deck-toolbar.icons-only) .tb-label {
    display: none;
  }
  :global(.show-preview-bar) .text-btn {
    gap: 5px;
  }
  :global(.show-preview-bar) .tb-icon {
    display: inline-flex;
  }
  :global(.show-preview-bar) .pv-live {
    color: var(--text);
    background: var(--accent-tint);
    border-color: var(--accent);
  }
</style>
