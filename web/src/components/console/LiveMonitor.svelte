<script>
  // What the projector shows, small.
  import { useConsole } from '../../lib/console/console.svelte.js';
  import SlideCanvas from '../SlideCanvas.svelte';
  import WebPagePicture from './WebPagePicture.svelte';

  const { t, server } = useConsole();
</script>

<div class="monitor-wrap">
  <div class="monitor-box live-monitor">
    <SlideCanvas
      slide={server.liveSlide}
      page={server.livePage}
      theme={server.liveTheme}
      media={server.layers?.media}
      liveBackground={server.liveBackground}
      propsLayer={server.layers?.props}
      alertStyle={{ location: server.settings?.alert_location, background: server.settings?.alert_background_color, color: server.settings?.alert_font_color, size: server.settings?.alert_font_size }}
      mask={server.mask}
      allCaps={server.allCaps}
      customFormatTags={server.customFormatTags}
      showProps={true}
      imageBackground={server.settings?.image_background_color}
      slideItems={server.liveSlideItems}
      overlays={server.projectorOverlays}
      clockOffset={server.clockOffset}
      balanceLines={server.settings?.balance_lines ?? false}
      slideNumber={server.settings?.include_slide_number_in_footer && server.live?.item?.slides?.length ? `${(server.live.slide_index ?? 0) + 1}/${server.live.item.slides.length}` : null}
      logoImage={server.settings?.logo_image ?? null}
      logoBackground={server.settings?.logo_background_color || '#000000'}
    />
    <!-- Black looks like an empty slide, and what is still heard can't be seen. -->
    {#if server.mask !== 'normal'}
      <div class="mask-note" role="status">
        <strong>{t(server.mask === 'black' ? 'black_on' : server.offAirKey)}</strong>
        {#if server.mpv?.playing && !server.mpv.paused}<span>{t('black_sound')}</span>{/if}
      </div>
    {/if}
    {#if server.webPage?.controls}
      {#key server.webPage.item_id}<WebPagePicture of="live" item={server.webPage.item_id} />{/key}
    {/if}
  </div>
</div>

<style>
  @import './console.css';

  .live-monitor {
    position: relative;
  }
  .mask-note {
    position: absolute;
    left: 50%;
    bottom: 8px;
    transform: translateX(-50%);
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 0 var(--sp-2);
    width: max-content;
    max-width: calc(100% - 16px);
    padding: var(--sp-1) var(--sp-2);
    background: var(--scrim);
    border: 1px solid var(--warn);
    border-radius: var(--r-sm);
    font-size: var(--text-xs);
    color: var(--warn-text);
    text-align: center;
    pointer-events: none;
  }
  :global(.off-air) .live-monitor {
    border-color: var(--warn);
  }
</style>
