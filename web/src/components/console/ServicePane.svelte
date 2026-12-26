<script>
  // The service manager.
  import { mdiNoteTextOutline } from '@mdi/js';
  import { api } from '../../lib/api.js';
  import { sectionTone } from '../../lib/chords.js';
  import { stripOpenLpTags } from '../../lib/formatTags.js';
  import { stepTip } from '../../lib/serviceSteps.js';
  import * as icons from '../../lib/icons.js';
  import { fitToolbar } from '../../lib/console/fitToolbar.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Chip from '../../lib/ui/Chip.svelte';
  import EmptyState from '../../lib/ui/EmptyState.svelte';
  import Icon from '../Icon.svelte';
  import MediaMarks from '../MediaMarks.svelte';

  const { t, server, layout, show, serviceList, serviceFile, drag, dialogs, editors, pco, keys } = useConsole();
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="panel service-panel"
  class:drop-active={drag.target === 'service'}
  ondragover={(e) => drag.allow(e, 'service')}
  ondragleave={() => { if (drag.target === 'service') drag.target = null; }}
  ondrop={(e) => drag.dropOnService(e, null)}
>
  <div class="deck-head service-head" {@attach fitToolbar}>
    <strong title={server.serviceModified ? t('service_unsaved') : ''}>{t('service')} ({server.service.length}){server.serviceModified ? ' *' : ''}</strong>
    <div class="row-gap">
      <button class="icon-btn" aria-label={t('service_undo')} title={keys.tip(stepTip(t, server.serviceUndo), 'service_undo')} disabled={!server.serviceUndo} onclick={() => serviceList.undo()}>
        <Icon path={icons.mdiUndo} size={15} />
      </button>
      <button class="icon-btn" aria-label={t('service_redo')} title={keys.tip(stepTip(t, server.serviceRedo, true), 'service_redo')} disabled={!server.serviceRedo} onclick={() => serviceList.undo(true)}>
        <Icon path={icons.mdiRedo} size={15} />
      </button>
      <button class="icon-btn" title={t('new_service')} onclick={serviceFile.startNew}>
        <Icon path={icons.mdiFilePlusOutline} size={15} />
      </button>
      <button class="icon-btn" title={t('open_service')} onclick={serviceFile.open}>
        <Icon path={icons.mdiFolderOpenOutline} size={15} />
      </button>
      <button class="icon-btn" title={t('save_service')} onclick={serviceFile.save}>
        <Icon path={icons.mdiContentSaveOutline} size={15} />
      </button>
      <button class="icon-btn if-room" title={keys.tip(t('print_service'), 'print_service')} onclick={dialogs.openPrint}>
        <Icon path={icons.mdiPrinterOutline} size={15} />
      </button>
      {#if pco.status?.linked_plan}
        <button
          class="icon-btn"
          disabled={pco.busy}
          onclick={pco.resync}
          title="{t('resync_pco')}: {pco.status.linked_plan.title}"
        >
          <Icon path={icons.mdiRefresh} size={15} />
        </button>
      {/if}
    </div>
  </div>
  <div class="list compact-list">
    {#each server.service as item, idx (item.id)}
      <button
        class="compact-row service-item-row"
        class:active-service={server.activeServiceIdx === idx}
        class:selected={serviceList.selected === idx}
        class:drop-row={drag.target === `service-row-${idx}`}
        draggable="true"
        ondragstart={(e) => drag.start(e, { type: 'service', index: idx })}
        ondragend={drag.end}
        ondragover={(e) => { e.stopPropagation(); drag.allow(e, `service-row-${idx}`); }}
        ondrop={(e) => drag.dropOnService(e, idx)}
        onclick={() => { serviceList.selected = idx; if (layout.mode === 'show') show.scrollTo(idx); else if (server.settings?.preview_on_service_click !== false) api.serviceSelect(idx, false); }}
        ondblclick={() => { serviceList.selected = idx; api.serviceSelect(idx, true); }}
        oncontextmenu={(e) => { serviceList.selected = idx; dialogs.openContextMenu(e, 'service', { item, idx }); }}
        title={item.theme_name ? `${t('theme')}: ${item.theme_name}` : ''}
      >
        <!-- svelte-ignore a11y_click_events_have_key_events a11y_no_static_element_interactions -->
        <span class="svc-caret" title={serviceList.expanded[item.id] ? t('collapse') : t('expand')} onclick={(e) => serviceList.toggleExpand(item, e)}>{serviceList.expanded[item.id] ? '▾' : '▸'}</span>
        <span class="kind-dot {item.kind}"></span>
        <span class="svc-title">{item.title}</span>
        <MediaMarks {item} {t} />
        {#if item.theme_name}
          <span class="row-muted svc-theme">{item.theme_name}</span>
        {/if}
        {#if item.notes}
          <span class="note-badge" title={item.notes}><Icon path={mdiNoteTextOutline} size={14} /></span>
        {/if}
      </button>
      {#if serviceList.expanded[item.id]}
        <div class="svc-children">
          {#each item.slides as sl, si}
            <button
              class="svc-child"
              class:active-service={server.activeServiceIdx === idx && server.live?.slide_index === si}
              onclick={() => serviceList.openSlide(idx, si, false)}
              ondblclick={() => serviceList.openSlide(idx, si, true)}
            >
              <Chip tone={sectionTone(sl.section_type)} class="tag-pill small">{sl.tag}</Chip>
              <span class="svc-child-text">{stripOpenLpTags(sl.text).split('\n')[0]}</span>
            </button>
          {/each}
        </div>
      {/if}
    {/each}
    {#if server.service.length === 0}
      <EmptyState icon={icons.mdiPlaylistPlay} message={t('empty_service')} />
    {/if}
  </div>
  <!-- OpenLP-style bottom Service Manager action toolbar -->
  <div class="deck-toolbar" {@attach fitToolbar}>
    <div class="row-gap">
      <button
        class="icon-btn"
        title={t('move_top')}
        disabled={serviceList.selected == null || serviceList.selected <= 0}
        onclick={() => { api.serviceMove(serviceList.selected, 0); serviceList.selected = 0; }}
      ><Icon path={icons.mdiArrowCollapseUp} size={15} /></button>
      <button
        class="icon-btn"
        title={t('move_up')}
        disabled={serviceList.selected == null || serviceList.selected <= 0}
        onclick={() => { api.serviceMove(serviceList.selected, serviceList.selected - 1); serviceList.selected = serviceList.selected - 1; }}
      ><Icon path={icons.mdiArrowUp} size={15} /></button>
      <button
        class="icon-btn"
        title={t('move_down')}
        disabled={serviceList.selected == null || serviceList.selected >= server.service.length - 1}
        onclick={() => { api.serviceMove(serviceList.selected, serviceList.selected + 1); serviceList.selected = serviceList.selected + 1; }}
      ><Icon path={icons.mdiArrowDown} size={15} /></button>
      <button
        class="icon-btn"
        title={t('move_bottom')}
        disabled={serviceList.selected == null || serviceList.selected >= server.service.length - 1}
        onclick={() => { const last = server.service.length - 1; api.serviceMove(serviceList.selected, last); serviceList.selected = last; }}
      ><Icon path={icons.mdiArrowCollapseDown} size={15} /></button>
      <button
        class="icon-btn"
        title={`${t('remove_from_service')} (Delete)`}
        disabled={serviceList.selected == null}
        onclick={() => serviceList.remove(serviceList.selected)}
      ><Icon path={icons.mdiDeleteOutline} size={15} /></button>
      <button
        class="icon-btn"
        title={t('send_live')}
        disabled={serviceList.selected == null}
        onclick={() => api.serviceSelect(serviceList.selected, true)}
      ><Icon path={icons.mdiMonitor} size={15} /></button>
      <button
        class="icon-btn"
        title={t('edit_note')}
        disabled={serviceList.selected == null}
        onclick={() => { const it = server.service[serviceList.selected]; editors.note = { index: serviceList.selected, title: it.title, notes: it.notes || '' }; }}
      ><Icon path={mdiNoteTextOutline} size={15} /></button>
      <button
        class="icon-btn"
        title={t('change_item_theme')}
        disabled={serviceList.selected == null}
        onclick={() => { const it = server.service[serviceList.selected]; dialogs.itemTheme = { idx: serviceList.selected, title: it.title, theme: it.theme_name || '' }; }}
      ><Icon path={icons.mdiImageOutline} size={15} /></button>
      <button
        class="icon-btn"
        title={Object.values(serviceList.expanded).some(Boolean) ? t('collapse_all') : t('expand_all')}
        disabled={server.service.length === 0}
        onclick={() => { serviceList.expanded = Object.values(serviceList.expanded).some(Boolean) ? {} : Object.fromEntries(server.service.map((it) => [it.id, true])); }}
      >{Object.values(serviceList.expanded).some(Boolean) ? '▴' : '▾'}</button>
    </div>
  </div>
</div>

<style>
  @import './console.css';

  /* Seven buttons beside the title on a 1280 px laptop: closer together, and when that isn't
     enough Print is left to the File menu and its key. */
  .service-head {
    padding-right: 6px;
  }
  .service-head strong {
    flex-shrink: 0;
    white-space: nowrap;
  }
  .service-head .row-gap {
    gap: 2px;
  }
  .service-head:global(.tight) .row-gap {
    gap: 0;
  }
  .service-head:global(.tight) .icon-btn {
    width: 26px;
  }
  .service-head:global(.icons-only) .if-room {
    display: none;
  }
  .svc-caret {
    width: 14px;
    flex-shrink: 0;
    color: var(--muted);
    cursor: pointer;
  }
  .svc-theme {
    margin-left: auto;
    max-width: 40%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .svc-children {
    display: flex;
    flex-direction: column;
    padding: 0 0 4px 26px;
  }
  .svc-child {
    display: flex;
    gap: 6px;
    align-items: center;
    background: transparent;
    border: none;
    padding: 2px 6px;
    text-align: left;
    color: var(--muted);
    font-size: var(--text-sm);
    border-radius: var(--r-xs);
  }
  .svc-child:hover {
    background: var(--panel-2);
  }
  .svc-child.active-service {
    color: var(--text-1);
  }
  .svc-child-text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  :global(.control-shell.off-air) .service-item-row.active-service {
    background: var(--warn-tint);
  }
  :global(.control-shell.off-air) .service-item-row.active-service:not(.selected) {
    box-shadow: inset 0 0 0 1px var(--warn-line);
  }
  .service-item-row.active-service:not(.selected) {
    background: var(--live-tint);
    box-shadow: inset 0 0 0 1px var(--live-line);
  }

  /* On the projector and selected: the live wash stays, the outline says it is selected. */
  .service-item-row.active-service.selected {
    background: var(--live-tint);
  }
  .svc-title {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .note-badge {
    display: inline-flex;
    flex-shrink: 0;
    color: var(--warn);
  }
</style>
