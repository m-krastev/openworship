<script>
  // The service manager.
  import { mdiNoteTextOutline } from '@mdi/js';
  import { api } from '../../lib/api.js';
  import { sectionTone } from '../../lib/chords.js';
  import { fitToolbar } from '../../lib/console/fitToolbar.js';
  import { kindIcon } from '../../lib/kindIcon.js';
  import { stripOpenLpTags } from '../../lib/formatTags.js';
  import * as icons from '../../lib/icons.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Chip from '../../lib/ui/Chip.svelte';
  import EmptyState from '../../lib/ui/EmptyState.svelte';
  import Icon from '../Icon.svelte';
  import MediaMarks from '../MediaMarks.svelte';

  const { t, server, layout, show, serviceList, drag, dialogs, pco } = useConsole();
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="panel service-panel"
  role="region"
  aria-label={t('service')}
  class:drop-active={drag.target === 'service'}
  ondragover={(e) => drag.allow(e, 'service')}
  ondragleave={() => { if (drag.target === 'service') drag.target = null; }}
  ondrop={(e) => drag.dropOnService(e, null)}
>
  <div class="deck-toolbar service-head" {@attach fitToolbar}>
    <div class="row-gap">
      <button
        class="icon-btn"
        title={t('move_up')}
        disabled={serviceList.selected == null || serviceList.selected <= 0}
        onclick={() => serviceList.move(serviceList.selectedId, -1)}
      ><Icon path={icons.mdiArrowUp} size={16} /></button>
      <button
        class="icon-btn"
        title={t('move_down')}
        disabled={serviceList.selected == null || serviceList.selected >= server.service.length - 1}
        onclick={() => serviceList.move(serviceList.selectedId, 1)}
      ><Icon path={icons.mdiArrowDown} size={16} /></button>
      <button
        class="icon-btn"
        title={`${t('remove_from_service')} (Delete)`}
        disabled={serviceList.selected == null}
        onclick={() => serviceList.remove(serviceList.selectedId)}
      ><Icon path={icons.mdiDeleteOutline} size={16} /></button>
      <button
        class="icon-btn"
        title={t('send_live')}
        disabled={serviceList.selected == null}
        onclick={() => api.serviceSelect(serviceList.selectedId, true)}
      ><Icon path={icons.mdiMonitor} size={16} /></button>
      <button
        class="icon-btn"
        title={Object.values(serviceList.expanded).some(Boolean) ? t('collapse_all') : t('expand_all')}
        disabled={server.service.length === 0}
        onclick={() => { serviceList.expanded = Object.values(serviceList.expanded).some(Boolean) ? {} : Object.fromEntries(server.service.map((it) => [it.id, true])); }}
      ><Icon path={Object.values(serviceList.expanded).some(Boolean) ? icons.mdiUnfoldLessHorizontal : icons.mdiUnfoldMoreHorizontal} size={16} /></button>
      {#if pco.status?.linked_plan}
        <button
          class="icon-btn"
          disabled={pco.busy}
          onclick={pco.resync}
          title="{t('resync_pco')}: {pco.status.linked_plan.title}"
        >
          <Icon path={icons.mdiRefresh} size={16} />
        </button>
      {/if}
    </div>
    {#if server.serviceModified}<strong class="svc-star" role="img" aria-label={t('service_unsaved')} title={t('service_unsaved')}>*</strong>{/if}
  </div>
  <div class="list compact-list">
    {#each server.service as item, idx (item.id)}
      <button
        class="compact-row service-item-row"
        class:active-service={server.activeServiceIdx === idx}
        class:selected={serviceList.selectedId === item.id}
        class:drop-row={drag.target === `service-row-${idx}`}
        draggable="true"
        ondragstart={(e) => drag.start(e, { type: 'service', id: item.id })}
        ondragend={drag.end}
        ondragover={(e) => { e.stopPropagation(); drag.allow(e, `service-row-${idx}`); }}
        ondrop={(e) => drag.dropOnService(e, idx)}
        onclick={() => { serviceList.selectedId = item.id; if (layout.mode === 'show') show.scrollTo(idx); else if (server.settings?.preview_on_service_click !== false) api.serviceSelect(item.id, false); }}
        ondblclick={() => { serviceList.selectedId = item.id; api.serviceSelect(item.id, true); }}
        oncontextmenu={(e) => { serviceList.selectedId = item.id; dialogs.openContextMenu(e, 'service', { id: item.id }); }}
        title={item.theme_name ? `${t('theme')}: ${item.theme_name}` : ''}
      >
        <!-- svelte-ignore a11y_click_events_have_key_events a11y_no_static_element_interactions -->
        <span class="svc-caret" title={serviceList.expanded[item.id] ? t('collapse') : t('expand')} onclick={(e) => serviceList.toggleExpand(item, e)}><Icon path={serviceList.expanded[item.id] ? icons.mdiMenuDown : icons.mdiMenuRight} /></span>
        <span class="kind"><Icon path={kindIcon(item.kind)} /></span>
        <span class="svc-title">{item.title}</span>
        <MediaMarks {item} {t} />
        {#if item.theme_name}
          <span class="row-muted svc-theme">{item.theme_name}</span>
        {/if}
        {#if item.notes}
          <span class="note-badge" title={item.notes}><Icon path={mdiNoteTextOutline} size={16} /></span>
        {/if}
      </button>
      {#if serviceList.expanded[item.id]}
        <div class="svc-children">
          {#each item.slides as sl, si}
            <button
              class="svc-child"
              class:active-service={show.liveRow === idx && show.liveCard === si}
              onclick={() => serviceList.openSlide(item, si, false)}
              ondblclick={() => serviceList.openSlide(item, si, true)}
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
</div>

<style>
  @import './console.css';

  /* The service has changes that aren't saved. */
  .svc-star {
    padding: 0 var(--sp-1);
    font-size: var(--text-xl);
    line-height: 1;
    transform: translateY(3px);
    cursor: default;
  }
  .svc-caret {
    display: inline-flex;
    margin: 0 calc(-1 * var(--sp-1));
    flex-shrink: 0;
    color: var(--text-2);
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
    padding: 0 0 var(--sp-1) var(--sp-6);
  }
  .svc-child {
    display: flex;
    gap: var(--sp-2);
    align-items: center;
    background: transparent;
    border: none;
    padding: var(--sp-1) var(--sp-2);
    text-align: left;
    color: var(--text-2);
    font-size: var(--text-md);
    border-radius: var(--r-sm);
  }
  .svc-child:hover {
    background: var(--hover);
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
