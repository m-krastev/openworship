<script>
  // What the projector shows, small.
  import { useConsole } from '../../lib/console/console.svelte.js';
  import SlideCanvas from '../SlideCanvas.svelte';
  import WebPageControls from './WebPageControls.svelte';
  import WebPagePicture from './WebPagePicture.svelte';

  const { server } = useConsole();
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
      animate={false}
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
    {#if server.webPage?.controls}
      {#key server.webPage.item_id}<WebPagePicture />{/key}
    {/if}
  </div>
</div>
<WebPageControls />

<style>
  @import './console.css';

  .live-monitor {
    position: relative;
  }
  :global(.off-air) .live-monitor {
    border-color: var(--warn);
  }
</style>
