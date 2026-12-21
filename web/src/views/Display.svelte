<script>
  import { snapshot } from '../lib/ws.js';
  import SlideCanvas from '../components/SlideCanvas.svelte';

  let layers = $derived($snapshot?.layers);
  let item = $derived(layers?.slide?.item);
  let slideIdx = $derived(layers?.slide?.slide_index ?? 0);
  let slide = $derived(item?.slides?.[slideIdx] ?? null);
  let slideNumber = $derived(
    settings?.include_slide_number_in_footer && item?.slides?.length
      ? `${slideIdx + 1}/${item.slides.length}`
      : null
  );
  let liveTheme = $derived($snapshot?.live_theme ?? null);
  let settings = $derived($snapshot?.settings);
  let allCaps = $derived(settings?.all_caps ?? false);
  let customFormatTags = $derived(settings?.custom_format_tags ?? []);
  let slideTransitions = $derived(settings?.slide_transitions ?? true);
  let nextPreload = $derived($snapshot?.next_preload_media);
  // Overlays and the live slide's items (src/overlays.rs), timed by the server's clock.
  let ov = $derived($snapshot?.overlays);
  let clockOffset = $derived(ov?.now_ms ? ov.now_ms - Date.now() : 0);
  let slideItems = $derived(ov?.live_items?.length ? { items: ov.live_items, since: ov.live_since_ms } : null);

  function toggleFullscreen() {
    if (!document.fullscreenElement) {
      document.documentElement.requestFullscreen?.().catch(() => {});
    } else {
      document.exitFullscreen?.().catch(() => {});
    }
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="display-fullscreen" ondblclick={toggleFullscreen}>
  <SlideCanvas
    {slide}
    theme={liveTheme}
    media={layers?.media}
    propsLayer={layers?.props}
    alertStyle={{ location: settings?.alert_location, background: settings?.alert_background_color, color: settings?.alert_font_color, size: settings?.alert_font_size }}
    mask={layers?.mask || 'normal'}
    {allCaps}
    {customFormatTags}
    animate={slideTransitions}
    showProps={true}
    isOutput={true}
    imageBackground={settings?.image_background_color}
    {slideItems}
    overlays={ov?.active}
    {clockOffset}
    balanceLines={settings?.balance_lines ?? false}
    {slideNumber}
    logoImage={settings?.logo_image ?? null}
    logoBackground={settings?.logo_background_color || '#000000'}
  />

  {#if nextPreload}
    <img class="preload" src={nextPreload} alt="" />
  {/if}
</div>

<style>
  .display-fullscreen {
    width: 100vw;
    height: 100vh;
    overflow: hidden;
    background: #000;
    cursor: none;
  }

  .preload {
    position: absolute;
    width: 1px;
    height: 1px;
    opacity: 0;
    pointer-events: none;
  }
</style>
