<script>
  // Classic: Preview (drop target for songs, Bibles, custom slides and themes).
  import { api, pictureUrl } from '../../lib/api.js';
  import { sectionTone } from '../../lib/chords.js';
  import { stripOpenLpTags } from '../../lib/formatTags.js';
  import * as icons from '../../lib/icons.js';
  import { fitToolbar } from '../../lib/console/fitToolbar.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Chip from '../../lib/ui/Chip.svelte';
  import Icon from '../Icon.svelte';
  import MediaMarks from '../MediaMarks.svelte';
  import SlideCanvas from '../SlideCanvas.svelte';
  import SlideGrid from '../SlideGrid.svelte';
  import SlideViewToggle from '../SlideViewToggle.svelte';
  import PreviewActions from './PreviewActions.svelte';

  const { t, server, layout, drag, dialogs } = useConsole();
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<section
  class="panel deck-panel"
  class:drop-active={drag.target === 'preview'}
  ondragover={(e) => drag.allow(e, 'preview')}
  ondragleave={() => { if (drag.target === 'preview') drag.target = null; }}
  ondrop={drag.dropOnPreview}
>
  <div class="deck-head preview-head">
    <div class="row-gap deck-title">
      <Icon path={icons.mdiMagnify} size={15} />
      <strong title={server.preview?.item?.title || ''}>{server.preview?.item?.title || t('preview')}</strong>
      <MediaMarks item={server.preview?.item} {t} />
    </div>
    <SlideViewToggle panel="preview" bind:view={layout.previewView} bind:size={layout.previewCardSize} lang={server.lang} />
  </div>

  {#if layout.previewView === 'grid'}
  <SlideGrid
    item={server.preview?.item}
    index={server.preview?.slide_index ?? 0}
    theme={server.previewTheme}
    imageBackground={server.settings?.image_background_color}
    customFormatTags={server.customFormatTags}
    allCaps={server.allCaps}
    size={layout.previewCardSize}
    lang={server.lang}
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
  {:else}
  <div class="slides-grid">
    {#if server.preview?.item}
      {#each server.preview.item.slides as sl, idx}
        <button
          class="slide-card"
          class:selected={server.preview.slide_index === idx}
          onclick={() => api.setPreviewSlide(idx)}
          ondblclick={() => api.setLive(server.preview.item, idx)}
          oncontextmenu={(e) => dialogs.previewSlideMenu(e, sl, idx)}
          title={t('slide_row_hint_layout')}
        >
          <Chip tone={sectionTone(sl.section_type)} class="tag-pill">{sl.tag}</Chip>
          {#if server.slideHasLayout(server.preview.item, idx)}<span class="layout-mark" title={t('le_has_layout')}><Icon path={icons.mdiViewDashboardEditOutline} size={12} /></span>{/if}
          {#if sl.image}<img class="slide-thumb" src={pictureUrl(sl.image, 320)} alt="" loading="lazy" decoding="async" />{/if}
          <span class="slide-preview-text">{stripOpenLpTags(sl.text)}{#if server.previewNotes[idx]}<span class="team-note" title={t('team_note')}>{server.previewNotes[idx]}</span>{/if}</span>
        </button>
      {/each}
    {:else}
      <div class="empty-hint">{t('empty_preview')}</div>
    {/if}
  </div>
  {/if}

  <div class="deck-toolbar" {@attach fitToolbar}>
    <div class="row-gap">
      <button
        class="icon-btn"
        title={t('first_slide')}
        disabled={!server.preview?.item || (server.preview?.slide_index ?? 0) <= 0}
        onclick={() => api.setPreviewSlide(0)}
      ><Icon path={icons.mdiArrowCollapseUp} size={16} /></button>
      <button
        class="icon-btn"
        title={t('prev_slide')}
        disabled={!server.preview?.item || (server.preview?.slide_index ?? 0) <= 0}
        onclick={() => api.setPreviewSlide((server.preview?.slide_index ?? 0) - 1)}
      ><Icon path={icons.mdiArrowUp} size={16} /></button>
      <button
        class="icon-btn"
        title={t('next_slide')}
        disabled={!server.preview?.item || (server.preview?.slide_index ?? 0) >= (server.preview?.item?.slides?.length ?? 1) - 1}
        onclick={() => api.setPreviewSlide((server.preview?.slide_index ?? 0) + 1)}
      ><Icon path={icons.mdiArrowDown} size={16} /></button>
      <button
        class="icon-btn"
        title={t('last_slide')}
        disabled={!server.preview?.item || (server.preview?.slide_index ?? 0) >= (server.preview?.item?.slides?.length ?? 1) - 1}
        onclick={() => api.setPreviewSlide((server.preview?.item?.slides?.length ?? 1) - 1)}
      ><Icon path={icons.mdiArrowCollapseDown} size={16} /></button>
      <PreviewActions />
    </div>
  </div>

  <div class="monitor-wrap">
    <div class="monitor-box">
      <SlideCanvas
        slide={server.previewSlide}
        page={server.previewPage}
        theme={server.previewTheme}
        media={server.layers?.media}
        propsLayer={null}
        mask="normal"
        allCaps={server.allCaps}
        customFormatTags={server.customFormatTags}
        animate={false}
        showProps={false}
        imageBackground={server.settings?.image_background_color}
        slideItems={server.previewSlideItems}
        balanceLines={server.settings?.balance_lines ?? false}
        slideNumber={server.settings?.include_slide_number_in_footer && server.preview?.item?.slides?.length ? `${(server.preview.slide_index ?? 0) + 1}/${server.preview.item.slides.length}` : null}
      />
    </div>
  </div>
</section>

<style>
  @import './console.css';
</style>
