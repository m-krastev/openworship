<script>
  import { snapshot } from '../lib/ws.js';
  import SlideCanvas from '../components/SlideCanvas.svelte';

  let layers = $derived($snapshot?.layers);
  let item = $derived(layers?.slide?.item);
  let slideIdx = $derived(layers?.slide?.slide_index ?? 0);
  let slide = $derived(item?.slides?.[slideIdx] ?? null);
  let liveTheme = $derived($snapshot?.live_theme ?? null);
  let allCaps = $derived($snapshot?.all_caps ?? false);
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
    mask={layers?.mask || 'normal'}
    {allCaps}
    animate={true}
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
