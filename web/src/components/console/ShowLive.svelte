<script>
  // Show layout, right: the live output, its controls, what comes next, and the overlays.
  import { api } from '../../lib/api.js';
  import * as icons from '../../lib/icons.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Icon from '../Icon.svelte';
  import MediaMarks from '../MediaMarks.svelte';
  import OverlayPanel from '../OverlayPanel.svelte';
  import PlayerBar from '../PlayerBar.svelte';
  import SlideGrid from '../SlideGrid.svelte';
  import LiveBackgroundNotice from './LiveBackgroundNotice.svelte';
  import WebPageControls from './WebPageControls.svelte';
  import WebPageNotice from './WebPageNotice.svelte';
  import LiveMonitor from './LiveMonitor.svelte';
  import LoopControls from './LoopControls.svelte';
  import SectionBar from './SectionBar.svelte';

  const { t, server, show, drag, dialogs, keys } = useConsole();
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<section
  class="panel deck-panel live-panel show-side"
  class:drop-active={drag.target === 'live'}
  ondragover={(e) => drag.allow(e, 'live')}
  ondragleave={() => { if (drag.target === 'live') drag.target = null; }}
  ondrop={drag.dropOnLive}
>
  <div class="deck-head live-head">
    <div class="row-gap deck-title">
      <Icon path={icons.mdiMonitor} size={15} />
      {#if server.live?.item}<span class="live-dot" title={t(server.offAir ? server.offAirKey : 'live')}></span>{/if}
      <strong title={server.live?.item?.title || ''}>{server.live?.item?.title || t('live')}</strong>
      <MediaMarks item={server.live?.item} {t} />
    </div>
  </div>
  <LiveMonitor />
  <PlayerBar mpv={server.mpv} item={server.live?.item} clockOffset={server.clockOffset} lang={server.lang} />

  <!-- Blank / Black / Theme / Clear: always on screen in this layout. -->
  <div class="mask-row" role="group" aria-label={t('live')}>
    <button type="button" class="mask-btn mask-show" class:on={server.mask === 'normal'} aria-pressed={server.mask === 'normal'} title={t('show_slide')} onclick={() => api.setMask('normal')}>
      <Icon path={icons.mdiMonitor} size={16} /><span>{t('mask_show')}</span>
    </button>
    <button type="button" class="mask-btn mask-black" class:on={server.mask === 'black'} aria-pressed={server.mask === 'black'} title={keys.tip(t('blank_screen'), 'blank')} onclick={() => api.setMask(server.mask === 'black' ? 'normal' : 'black')}>
      <Icon path={icons.mdiMonitorOff} size={16} /><span>{t('mask_black')}</span>
    </button>
    <button type="button" class="mask-btn mask-theme" class:on={server.mask === 'theme'} aria-pressed={server.mask === 'theme'} title={keys.tip(t('blank_theme'), 'theme')} onclick={() => api.setMask(server.mask === 'theme' ? 'normal' : 'theme')}>
      <Icon path={icons.mdiImageOutline} size={16} /><span>{t('mask_theme')}</span>
    </button>
    <button type="button" class="mask-btn mask-desktop" class:on={server.mask === 'desktop'} aria-pressed={server.mask === 'desktop'} title={keys.tip(t('show_desktop'), 'desktop')} onclick={() => api.setMask(server.mask === 'desktop' ? 'normal' : 'desktop')}>
      <Icon path={icons.mdiLaptop} size={16} /><span>{t('mask_desktop')}</span>
    </button>
  </div>
  <WebPageControls of="live" />

  <div class="deck-toolbar">
    <div class="row-gap">
      <button class="icon-btn big" title={keys.tip(t('prev_slide'), 'prev_slide_more')} onclick={() => api.livePrev()}>
        <Icon path={icons.mdiArrowUp} size={18} />
      </button>
      <button class="icon-btn big" title={keys.tip(t('next_slide'), 'next_slide_more')} onclick={() => api.liveNext()}>
        <Icon path={icons.mdiArrowDown} size={18} />
      </button>
      <button class="icon-btn big" title={keys.tip(t('live_undo'), 'undo_live')} disabled={!server.canUndo} onclick={() => api.liveUndo()}>
        <Icon path={icons.mdiUndo} size={16} />
      </button>
    </div>
    <div class="row-gap">
      <LoopControls />
    </div>
  </div>

  <SectionBar />

  <div class="show-next">
    <div class="show-next-label">{t('show_next')}</div>
    {#if show.upNextItem}
      <div class="show-next-body">
        <div class="show-next-card">
          <SlideGrid
            item={show.upNextItem}
            index={-1}
            theme={show.upNext.sameItem ? server.liveTheme : show.themeFor(show.upNext.row)}
            imageBackground={server.settings?.image_background_color}
            customFormatTags={server.customFormatTags}
            allCaps={server.allCaps}
            size="s"
            lang={server.lang}
            flow
            strip
            hint={t('show_slide_hint')}
            onselect={() => (show.upNext.sameItem ? api.liveSelectSlide(show.upNext.index) : show.select(show.upNext.row, show.upNext.index))}
          />
        </div>
        <div class="show-next-meta">
          {#if !show.upNext.sameItem}<strong title={show.upNext.item.title}>{show.upNext.item.title}</strong>{/if}
          <span>{show.upNext.slide.tag}</span>
        </div>
      </div>
    {:else}
      <div class="show-next-end">{t('show_next_end')}</div>
    {/if}
  </div>
  <LiveBackgroundNotice />
  <WebPageNotice />
  <OverlayPanel
    compact
    lang={server.lang}
    active={server.activeOverlayIds}
    libraryVersion={server.ovSnap?.library_version ?? 0}
    onEdit={(o) => (dialogs.layoutEditor = { mode: 'overlay', overlay: o })}
    onNew={(o) => (dialogs.layoutEditor = { mode: 'overlay', overlay: o })}
  />
</section>

<style>
  @import './console.css';

  .show-side {
    min-width: 0;
  }
  .mask-row {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 3px;
    flex-shrink: 0;
    padding: 6px;
    border-top: 1px solid var(--border);
  }
  .mask-btn {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 2px;
    min-width: 0;
    min-height: 46px;
    /* Narrow sides and gaps: "Изчисти" (Bulgarian Clear) fits whole at 1280x800, with a few px
       to spare for other fonts. */
    padding: 4px 1px;
    background: var(--panel-2);
    border: 1px solid var(--border);
    border-radius: var(--r-sm);
    font-size: var(--text-xs);
    font-weight: 600;
    color: var(--muted);
    touch-action: manipulation;
  }
  .mask-btn span {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .mask-btn:hover {
    color: var(--text-1);
    border-color: var(--text-3);
  }
  .mask-btn.on {
    color: var(--text-1);
    background: var(--accent-tint);
    border-color: var(--accent);
  }
  .mask-btn.mask-black.on {
    background: var(--warn-tint);
    border-color: var(--warn);
  }
  .mask-btn.mask-theme.on,
  .mask-btn.mask-desktop.on {
    background: var(--warn-tint);
    border-color: var(--preview);
  }
  .icon-btn.big {
    width: 38px;
    height: 34px;
  }

  /* Never shrinks: when the column is short (overlays, a background-audio bar), the overlay
     list below gives way and scrolls instead of the Next card being cut off. */
  .show-next {
    flex: 1 0 auto;
    padding: 6px 8px;
  }
  .show-next-label {
    margin-bottom: 4px;
    font-size: var(--text-xs);
    font-weight: 600;
    color: var(--muted);
  }
  .show-next-body {
    display: flex;
    align-items: flex-start;
    gap: 8px;
  }
  .show-next-card {
    flex-shrink: 0;
    width: 170px;
  }
  .show-next-card :global(.sg) {
    padding: 0;
  }
  .show-next-meta {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
    font-size: var(--text-sm);
    color: var(--muted);
  }
  .show-next-meta strong {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text);
  }
  .show-next-end {
    font-size: var(--text-sm);
    color: var(--muted);
  }
  @media (max-width: 1120px) {
    .show-side {
      order: -1;
    }
  }
</style>
