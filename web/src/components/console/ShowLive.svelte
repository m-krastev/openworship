<script>
  // Show layout, right: the live output, its controls, what comes next, and the overlays.
  import { api } from '../../lib/api.js';
  import * as icons from '../../lib/icons.js';
  import { MASKS } from '../../lib/console/masks.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Button from '../../lib/ui/Button.svelte';
  import Keycap from '../../lib/ui/Keycap.svelte';
  import Icon from '../Icon.svelte';
  import MediaMarks from '../MediaMarks.svelte';
  import OverlayPanel from '../OverlayPanel.svelte';
  import PlayerBar from '../PlayerBar.svelte';
  import SlideGrid from '../SlideGrid.svelte';
  import LiveBackgroundNotice from './LiveBackgroundNotice.svelte';
  import WebPageControls from './WebPageControls.svelte';
  import WebPageNotice from './WebPageNotice.svelte';
  import LiveMonitor from './LiveMonitor.svelte';
  import LoopButton from './LoopButton.svelte';
  import ReturnButton from './ReturnButton.svelte';
  import SectionBar from './SectionBar.svelte';

  const { t, server, serviceList, show, drag, dialogs, keys } = useConsole();
  const NEXT_KEY = { slide: 'next_slide', verse: 'show_next_verse', start: 'show_next_start', item: 'show_next_item', stay: 'show_last_slide' };
  /** The card is of the next service item, not of what the Next key does. */
  const cardIsItem = $derived(!show.next.card || show.next.key === 'item');

  function openCard() {
    if (cardIsItem) serviceList.step(1);
    else api.liveSelectSlide(show.upNext.index);
  }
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
    {#each MASKS as m (m.mode)}
      {@const on = server.mask === m.mode}
      <button type="button" class="mask-btn mask-{m.mode}" class:on aria-pressed={on} title={m.key ? keys.tip(t(m.says), m.key) : t(m.says)} onclick={() => api.setMask(on ? 'normal' : m.mode)}>
        <span class="mask-top"><Icon path={m.icon} size={20} />{#if keys.of(m.key)}<Keycap key={keys.of(m.key)} />{/if}</span><span>{t(m.word)}</span>
      </button>
    {/each}
  </div>
  <WebPageControls of="live" />

  <div class="deck-toolbar">
    <div class="row-gap">
      <button class="icon-btn big" title={keys.tip(t('prev_slide'), 'prev_slide_more')} onclick={() => api.livePrev()}>
        <Icon path={icons.mdiChevronLeft} size={24} />
      </button>
      <button class="icon-btn big" title={keys.tip(t('next_slide'), 'next_slide_more')} onclick={() => api.liveNext()}>
        <Icon path={icons.mdiChevronRight} size={24} />
      </button>
      <Button size="sm" class="show-undo" icon={icons.mdiUndo} title={t('live_undo')} disabled={!server.canUndo} keycap={keys.of('undo_live')} onclick={() => api.liveUndo()}>{t('show_undo')}</Button>
    </div>
    <LoopButton size={18} />
  </div>

  <ReturnButton />
  <SectionBar />

  <!-- What the Next key does, and what comes after this item: never one in the other's place. -->
  <div class="show-next">
    {#if show.next.key}
      <div class="show-next-label">
        {t(NEXT_KEY[show.next.key])}
        {#if show.next.key !== 'stay' && keys.of('next_slide')}<Keycap key={keys.of('next_slide')} />{/if}
      </div>
    {/if}
    {#if cardIsItem && show.next.key !== 'item' && show.next.item}
      <div class="show-next-label then">
        {t('show_next_item')}
        {#if keys.of('next_item')}<Keycap key={keys.of('next_item')} />{/if}
      </div>
    {/if}
    {#if show.upNextItem}
      <div class="show-next-body">
        <div class="show-next-card">
          <SlideGrid
            item={show.upNextItem}
            index={-1}
            theme={cardIsItem ? show.themeFor(show.upNext.row) : server.liveTheme}
            size="s"
            large={show.textCards}
            flow
            strip
            hint={t('show_slide_hint')}
            onselect={openCard}
          />
        </div>
        <div class="show-next-meta">
          {#if cardIsItem}
            <strong title={show.upNext.item.title}>{show.upNext.item.title}</strong>
          {:else if show.next.item}
            <button type="button" class="show-then" title={keys.tip(show.next.item.item.title, 'next_item')} onclick={() => serviceList.step(1)}>
              <span>{t('show_next_item')}</span>
              <strong>{show.next.item.item.title}</strong>
              {#if keys.of('next_item')}<Keycap key={keys.of('next_item')} />{/if}
            </button>
          {/if}
        </div>
      </div>
    {:else if show.next.item}
      <!-- (It has no slides.) -->
      <div class="show-next-meta"><strong title={show.next.item.item.title}>{show.next.item.item.title}</strong></div>
    {/if}
    {#if !show.next.item && !show.next.card && show.next.key !== 'verse' && server.service.length}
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
  .mask-top {
    display: flex;
    align-items: center;
    gap: 5px;
  }
  .mask-btn > span {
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
    display: flex;
    align-items: center;
    gap: 6px;
    min-height: 20px;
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
  .show-then {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 3px;
    max-width: 100%;
    padding: 4px 6px;
    background: transparent;
    border: 1px solid var(--border);
    border-radius: var(--r-sm);
    font-size: var(--text-xs);
    color: var(--muted);
    text-align: left;
  }
  .show-then:hover {
    background: var(--surface-2);
    border-color: var(--text-3);
  }
  .show-then strong {
    max-width: 100%;
    font-size: var(--text-sm);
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
