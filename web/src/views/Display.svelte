<script>
  import { snapshot } from '../lib/ws.js';
  import SlideCanvas from '../components/SlideCanvas.svelte';
  import Obs from './Obs.svelte';
  import { slideTransition } from '../lib/slideTransition.js';
  import { outputFromPath, outputLook, outputPath } from '../lib/outputs.js';

  // /display is the projector; /display/<id> a named output (src/outputs.rs). The server
  // already took out what an output doesn't show and put its theme in; `output` says how to
  // draw the rest (lib/outputs.js).
  let look = $derived(outputLook($snapshot?.output));
  let layers = $derived($snapshot?.layers);
  let item = $derived(layers?.slide?.item);
  let slideIdx = $derived(layers?.slide?.slide_index ?? 0);
  let liveSlide = $derived(item?.slides?.[slideIdx] ?? null);
  // A web page: here only on the projector itself (not on an output, nor on one that was deleted,
  // which shows the projector's slides), and only once the server has seen that it answers.
  const isProjector = outputPath(outputFromPath(location.pathname)) === '/display';
  let page = $derived(item?.web ? { url: item.web.url, title: item.title, zoom: item.web.zoom, shown: isProjector && !item.web.window && $snapshot?.web?.state === 'shown' } : null);
  let slide = $derived(liveSlide && !look.footer && liveSlide.footer ? { ...liveSlide, footer: '' } : liveSlide);
  let slideNumber = $derived(
    look.footer && settings?.include_slide_number_in_footer && item?.slides?.length
      ? `${slideIdx + 1}/${item.slides.length}`
      : null
  );
  let liveTheme = $derived($snapshot?.live_theme ?? null);
  let settings = $derived($snapshot?.settings);
  let allCaps = $derived(settings?.all_caps ?? false);
  let customFormatTags = $derived(settings?.custom_format_tags ?? []);
  let transition = $derived(slideTransition(settings));
  // Is this an earlier slide, or an earlier item, than the last one?
  let place = null;
  let back = $derived.by(() => {
    const now = [$snapshot?.active_service_index ?? -1, slideIdx];
    const was = place ?? now;
    place = now;
    return now[0] < was[0] || (now[0] === was[0] && now[1] < was[1]);
  });
  let ahead = $derived({ background: $snapshot?.next_background, picture: $snapshot?.next_picture });
  // Overlays and the live slide's items (src/overlays.rs), timed by the server's clock.
  let ov = $derived($snapshot?.overlays);
  let clockOffset = $derived(ov?.now_ms ? ov.now_ms - Date.now() : 0);
  let slideItems = $derived(ov?.live_items?.length ? { items: ov.live_items, since: ov.live_since_ms } : null);

  // A transparent output needs a transparent page (app.css gives it the console's dark one).
  $effect(() => {
    const root = document.documentElement;
    if (!look.transparent) return;
    root.classList.add('ow-transparent');
    return () => root.classList.remove('ow-transparent');
  });
  // Named outputs say which they are in the window's title (to find the right window).
  $effect(() => {
    // The projector's own title is how src/screens.rs finds its window on Windows.
    document.title = look.title || 'OpenWorship Projector';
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
<div class="display-fullscreen" class:framed={!!look.aspect} ondblclick={toggleFullscreen} style={look.pageStyle}>
  {#if look.lowerThird}
    <!-- The words only, as a lower third (the /obs look), on this output's background. -->
    {#key look.key}
      <Obs options={look.lowerThird} outputOverlays />
    {/key}
  {:else}
  <div class="display-frame" style={look.frameStyle}>
  <SlideCanvas
    {slide}
    {page}
    theme={liveTheme}
    media={layers?.media}
    liveBackground={layers?.slide?.background}
    propsLayer={layers?.props}
    alertStyle={{ location: settings?.alert_location, background: settings?.alert_background_color, color: settings?.alert_font_color, size: settings?.alert_font_size }}
    mask={layers?.mask || 'normal'}
    {allCaps}
    {customFormatTags}
    {transition}
    {back}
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
    background={look.background}
    {ahead}
  />
  </div>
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
  .display-frame {
    width: 100%;
    height: 100%;
  }
  /* An output with an aspect hint: that shape, as large as fits, centred. */
  .display-fullscreen.framed {
    display: flex;
    align-items: center;
    justify-content: center;
  }
</style>
