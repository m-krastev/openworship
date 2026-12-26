<script>
  // Show layout, middle: the whole service as one scrolling grid of slides.
  import { api } from '../../lib/api.js';
  import * as icons from '../../lib/icons.js';
  import { GRID_SIZES } from '../../lib/slideGrid.js';
  import { notesAt } from '../../lib/slideNotes.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Button from '../../lib/ui/Button.svelte';
  import Chip from '../../lib/ui/Chip.svelte';
  import EmptyState from '../../lib/ui/EmptyState.svelte';
  import Segmented from '../../lib/ui/Segmented.svelte';
  import Icon from '../Icon.svelte';
  import MediaMarks from '../MediaMarks.svelte';
  import SlideGrid from '../SlideGrid.svelte';

  const { t, count, server, show, dialogs } = useConsole();
</script>

<section class="panel show-panel">
  <div class="deck-head">
    <div class="row-gap deck-title">
      <Icon path={icons.mdiPlaylistPlay} size={16} />
      <strong>{t('show_service_slides')}</strong>
    </div>
    <div class="row-gap">
      <Segmented
        class="show-sizes"
        ariaLabel={t('slides_card_size')}
        value={show.cardSize}
        items={GRID_SIZES.map((sz) => ({ value: sz, label: t(`slides_size_${sz}_word`), title: t(`slides_size_${sz}`) }))}
        onValueChange={show.setCardSize}
      />
      {#if server.preview?.item}
        <Button variant="secondary" size="sm" icon={icons.mdiMagnify} active={show.previewOpen} aria-pressed={undefined}
         
          class="btn show-preview-btn"
         
          aria-expanded={show.previewOpen}
          title={show.previewOpen ? t('show_preview_close') : t('show_preview_open')}
          onclick={() => (show.previewOpen ? show.closePreview() : (show.previewOpen = true))}
        >{t('preview')}</Button>
      {/if}
    </div>
  </div>

  <div class="show-body">
  <div class="show-scroll" bind:this={show.scrollEl}>
    {#if server.live?.item && show.liveRow < 0}
      <div class="show-block live-block">
        <div class="show-item-head">
          <span class="kind-dot {server.live.item.kind}"></span>
          <span class="show-item-title" title={server.live.item.title}>{server.live.item.title}</span>
          <MediaMarks item={server.live.item} {t} />
          <span class="show-item-meta">{t('show_not_in_service')}</span>
          <Chip tone={server.offAir ? 'warn' : 'live'} dot class="deck-badge {server.offAir ? 'amber' : 'red'}">{t(server.offAir ? server.offAirKey : 'show_item_live')}</Chip>
        </div>
        <SlideGrid
          item={server.live.item}
          index={server.live.slide_index ?? 0}
          theme={server.liveTheme}
          imageBackground={server.settings?.image_background_color}
          customFormatTags={server.customFormatTags}
          allCaps={server.allCaps}
          size={show.cardSize}
          lang={server.lang}
          live
          flow
          strip
          comfortable
          hint={t('show_slide_hint')}
          notes={server.liveNotes}
          onselect={(idx) => api.liveSelectSlide(idx)}
          oncardmenu={(e, sl, idx) => dialogs.slideMenu(e, server.live.item, idx, 'live', server.liveTheme)}
          marked={(idx) => server.slideHasLayout(server.live.item, idx)}
          markHint={t('le_has_layout')}
        />
      </div>
    {/if}
    {#each server.service as item, row (item.id)}
      <div
        class="show-block"
        class:live-block={row === show.liveRow}
        data-row={row}
      >
        <div class="show-item-head">
          <span class="kind-dot {item.kind}"></span>
          <span class="show-item-title" title={item.title}>{item.title}</span>
          <MediaMarks {item} {t} />
          <span class="show-item-meta">
            {t(`print_kind_${item.kind}`)} · {item.slides?.length ?? 0} {count(item.slides?.length ?? 0, 'slide_one', 'slide_many')}
          </span>
          {#if row === show.liveRow}<Chip tone={server.offAir ? 'warn' : 'live'} dot class="deck-badge {server.offAir ? 'amber' : 'red'}">{t(server.offAir ? server.offAirKey : 'show_item_live')}</Chip>{/if}
          <button
            type="button"
            class="icon-btn"
            title={t('show_item_go_live')}
            disabled={!item.slides?.length}
            onclick={(e) => {
              show.select(row, 0);
              // Like OpenLP after "go live": the keys drive Live again, and a later Enter
              // doesn't press this button and restart the item.
              e.currentTarget.blur();
            }}
          ><Icon path={icons.mdiPlay} size={15} /></button>
        </div>
        <SlideGrid
          {item}
          index={row === show.liveRow ? (server.live?.slide_index ?? 0) : -1}
          theme={show.themeFor(row)}
          imageBackground={server.settings?.image_background_color}
          customFormatTags={server.customFormatTags}
          allCaps={server.allCaps}
          size={show.cardSize}
          lang={server.lang}
          live
          flow
          strip
          comfortable
          hint={t('show_slide_hint')}
          emptyText="—"
          notes={notesAt(server.teamNotes, 'service', row)}
          onselect={(idx) => show.select(row, idx)}
          oncardmenu={(e, sl, idx) => dialogs.slideMenu(e, item, idx, 'service', show.themeFor(row), row)}
          marked={(idx) => server.slideHasLayout(item, idx)}
          markHint={t('le_has_layout')}
        />
      </div>
    {/each}
    {#if server.service.length === 0 && !server.live?.item}
      <EmptyState class="show-empty" icon={icons.mdiPlaylistPlay} message={t('show_empty_service')} />
    {/if}
  </div>

  </div>
</section>

<style>
  @import './console.css';

  /* Black, theme only or desktop: nothing is marked as on the projector (red means it is). */
  :global(.off-air) .show-scroll :global(.sg-card.selected)::after {
    background: var(--warn);
  }
  :global(.control-shell.off-air) .show-block.live-block .show-item-head {
    background: var(--warn-tint);
  }
  .show-panel {
    min-width: 0;
  }
  .show-body {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .show-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding-bottom: 24px;
  }

  /* No content-visibility: measured with ~250 cards at 4x CPU throttle it made scrolling and
     Live steps slower (scroll 229 vs 75 ms main thread, step 32 vs 25 ms), not faster. */
  .show-block {
    border-bottom: 1px solid var(--border);
  }
  .show-item-head {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 34px;
    padding: 0 6px 0 12px;
    background: var(--panel-2);
    border-bottom: 1px solid var(--border);
    font-size: var(--text-md);
  }

  /* The live item: a faint tint and the LIVE badge, no outline. */
  .show-block.live-block .show-item-head {
    background: var(--live-tint);
  }
  .show-item-title {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
  }
  .show-item-meta {
    margin-right: auto;
    white-space: nowrap;
    font-size: var(--text-xs);
    color: var(--muted);
  }

  /* The grid follows the live slide with a little of what comes before and after in sight. */
  .show-scroll :global(.sg-card) {
    scroll-margin-block: 48px;
  }

  /* The live slide: the grid's own red outline plus a red live dot in its corner. */
  .show-scroll :global(.sg-card.selected) {
    position: relative;
  }
  .show-scroll :global(.sg-card.selected)::after {
    content: '';
    position: absolute;
    top: 7px;
    right: 7px;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--live);
    box-shadow: 0 0 0 2px rgba(0, 0, 0, 0.55);
    pointer-events: none;
  }
</style>
