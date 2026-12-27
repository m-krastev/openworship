<script>
  // Classic: Live (drop target for songs, Bibles, custom slides, service items and themes).
  import { api, pictureUrl } from '../../lib/api.js';
  import { sectionColor, sectionTone } from '../../lib/chords.js';
  import { stripOpenLpTags } from '../../lib/formatTags.js';
  import * as icons from '../../lib/icons.js';
  import { fitToolbar } from '../../lib/console/fitToolbar.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Chip from '../../lib/ui/Chip.svelte';
  import Icon from '../Icon.svelte';
  import MediaMarks from '../MediaMarks.svelte';
  import PlayerBar from '../PlayerBar.svelte';
  import SlideGrid from '../SlideGrid.svelte';
  import SlideViewToggle from '../SlideViewToggle.svelte';
  import SectionBar from './SectionBar.svelte';
  import LoopControls from './LoopControls.svelte';
  import ReturnButton from './ReturnButton.svelte';
  import LiveBackgroundNotice from './LiveBackgroundNotice.svelte';
  import WebPageControls from './WebPageControls.svelte';
  import WebPageNotice from './WebPageNotice.svelte';
  import LiveMonitor from './LiveMonitor.svelte';

  const { t, server, layout, drag, dialogs, keys } = useConsole();
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<section
  class="panel deck-panel live-panel"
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
    <SlideViewToggle panel="live" bind:view={layout.liveView} bind:size={layout.liveCardSize} lang={server.lang} />
  </div>

  <!-- Per-slide pills only where the section bar (at the bottom) isn't shown (Bible, custom slides,
       one-section songs): for songs the section bar does the same job in one row. -->
  {#if server.live?.item?.slides?.length && layout.liveView !== 'grid' && !server.sections.length}
    <div class="pills-bar">
      {#each server.live.item.slides as sl, idx}
        <button
          class="hotkey-pill"
          class:active={server.live.slide_index === idx}
          style="--pc: {sectionColor(sl.section_type)};"
          onclick={() => api.liveSelectSlide(idx)}
        >
          {sl.tag}
        </button>
      {/each}
    </div>
  {/if}

  {#if layout.liveView === 'grid'}
  <SlideGrid
    item={server.live?.item}
    index={server.live?.slide_index ?? 0}
    theme={server.liveTheme}
    imageBackground={server.settings?.image_background_color}
    customFormatTags={server.customFormatTags}
    allCaps={server.allCaps}
    size={layout.liveCardSize}
    lang={server.lang}
    live
    notes={server.liveNotes}
    onselect={(idx) => api.liveSelectSlide(idx)}
    oncardmenu={dialogs.liveSlideMenu}
    marked={(idx) => server.slideHasLayout(server.live?.item, idx)}
    markHint={t('le_has_layout')}
  />
  {:else}
  <div class="slides-grid">
    {#if server.live?.item}
      {#each server.live.item.slides as sl, idx}
        <button
          class="slide-card live-slide-btn"
          class:selected={server.live.slide_index === idx}
          onclick={() => api.liveSelectSlide(idx)}
          oncontextmenu={(e) => dialogs.liveSlideMenu(e, sl, idx)}
        >
          <Chip tone={sectionTone(sl.section_type)} class="tag-pill">{sl.tag}</Chip>
          {#if server.slideHasLayout(server.live.item, idx)}<span class="layout-mark" title={t('le_has_layout')}><Icon path={icons.mdiViewDashboardEditOutline} size={12} /></span>{/if}
          {#if sl.image}<img class="slide-thumb" src={pictureUrl(sl.image, 320)} alt="" loading="lazy" decoding="async" />{/if}
          <span class="slide-preview-text">{stripOpenLpTags(sl.text)}{#if server.liveNotes[idx]}<span class="team-note" title={t('team_note')}>{server.liveNotes[idx]}</span>{/if}</span>
        </button>
      {/each}
    {/if}
  </div>
  {/if}

  <LiveBackgroundNotice />
  <WebPageNotice />
  <!-- Section jump bar at the bottom, next to the slide keys (under the slides). -->
  <SectionBar atBottom />
  <ReturnButton />

  <div class="deck-toolbar" {@attach fitToolbar}>
    <div class="row-gap">
      <button class="icon-btn" title={keys.tip(t('prev_slide'), 'prev_slide_more')} onclick={() => api.livePrev()}>
        <Icon path={icons.mdiArrowUp} size={16} />
      </button>
      <button class="icon-btn" title={keys.tip(t('next_slide'), 'next_slide_more')} onclick={() => api.liveNext()}>
        <Icon path={icons.mdiArrowDown} size={16} />
      </button>
      <button class="icon-btn" title={keys.tip(t('live_undo'), 'undo_live')} disabled={!server.canUndo} onclick={() => api.liveUndo()}>
        <Icon path={icons.mdiUndo} size={16} />
      </button>
    </div>
    <div class="row-gap">
      <LoopControls />
      <button class="icon-btn" class:active-ico={server.mask === 'normal'} title={t('show_slide')} onclick={() => api.setMask('normal')}>
        <Icon path={icons.mdiMonitor} size={16} />
      </button>
      <button class="icon-btn" class:active-ico={server.mask === 'theme'} title={keys.tip(t('blank_theme'), 'theme')} onclick={() => api.setMask('theme')}>
        <Icon path={icons.mdiPaletteOutline} size={16} />
      </button>
      <button class="icon-btn" class:active-ico={server.mask === 'desktop'} title={keys.tip(t('show_desktop'), 'desktop')} onclick={() => api.setMask(server.mask === 'desktop' ? 'normal' : 'desktop')}>
        <Icon path={icons.mdiLaptop} size={16} />
      </button>
      <button class="icon-btn" class:danger-ico={server.mask === 'black'} title={keys.tip(t('blank_screen'), 'blank')} onclick={() => api.setMask('black')}>
        <Icon path={icons.mdiMonitorOff} size={16} />
      </button>
    </div>
  </div>

  <LiveMonitor />
  <WebPageControls of="live" />
  <PlayerBar mpv={server.mpv} item={server.live?.item} clockOffset={server.clockOffset} lang={server.lang} />
</section>

<style>
  @import './console.css';

  .icon-btn.danger-ico {
    background: var(--warn-tint);
    border-color: var(--warn);
    color: #fde68a;
  }
  :global(.control-shell.off-air) .slide-card.live-slide-btn.selected {
    background: var(--warn-tint);
  }
  :global(.control-shell.off-air) .slide-card.live-slide-btn.selected {
    box-shadow: inset 0 0 0 1px var(--warn-line);
  }
  :global(.control-shell.off-air) .slide-card.live-slide-btn.selected {
    border-left-color: var(--warn);
  }
  .pills-bar {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
    padding: 6px 8px;
    border-bottom: 1px solid var(--border);
    background: var(--surface-1);
  }
  .hotkey-pill {
    background: color-mix(in srgb, var(--pc) 16%, transparent);
    border: 1px solid color-mix(in srgb, var(--pc) 45%, transparent);
    color: var(--pc);
    font-size: var(--text-xs);
    font-weight: 600;
    padding: 3px 9px;
    border-radius: var(--r-sm);
  }
  .hotkey-pill.active {
    background: var(--pc);
    border-color: var(--pc);
    color: var(--on-accent);
  }
  .slide-card.live-slide-btn.selected {
    background: var(--live-tint);
    border-left-color: var(--live);
    box-shadow: inset 0 0 0 1px var(--live-line);
  }
</style>
