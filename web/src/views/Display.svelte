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
  let showBibleRefHeader = $derived(settings?.show_bible_ref_header ?? true);
  let customFormatTags = $derived(settings?.custom_format_tags ?? []);
  let slideTransitions = $derived(settings?.slide_transitions ?? true);
  let nextPreload = $derived($snapshot?.next_preload_media);
  let mask = $derived(layers?.mask || 'normal');

  $effect(() => {
    if (mask === 'desktop' && document.fullscreenElement) {
      document.exitFullscreen?.().catch(() => {});
    }
  });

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
    mask={layers?.mask || 'normal'}
    {allCaps}
    {showBibleRefHeader}
    {customFormatTags}
    animate={slideTransitions}
    showProps={true}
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
