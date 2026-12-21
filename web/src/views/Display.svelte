<script>
  import { snapshot } from '../lib/ws.js';
  import SlideCanvas from '../components/SlideCanvas.svelte';

  let layers = $derived($snapshot?.layers);
  let item = $derived(layers?.slide?.item);
  let slideIdx = $derived(layers?.slide?.slide_index ?? 0);
  let slide = $derived(item?.slides?.[slideIdx] ?? null);
  let liveTheme = $derived($snapshot?.live_theme ?? null);
  let settings = $derived($snapshot?.settings);
  let allCaps = $derived(settings?.all_caps ?? false);
  let customFormatTags = $derived(settings?.custom_format_tags ?? []);
  let slideTransitions = $derived(settings?.slide_transitions ?? true);
  let nextPreload = $derived($snapshot?.next_preload_media);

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
    balanceLines={settings?.balance_lines ?? false}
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
