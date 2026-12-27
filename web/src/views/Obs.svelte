<script>
  // /obs: the live slide as a broadcast lower third on a transparent page, for an OBS Browser
  // Source (1920×1080). White text with a dark outline by default; options in the address
  // (?box=1&pos=top&size=6&align=left&ref=0&lines=2, see lib/obs.js and the README), and
  // stable class names (.ow-obs, .ow-obs-band, .ow-obs-ref, .ow-obs-text) for OBS's own
  // "Custom CSS" box. Kept cheap for weak PCs: no blur, no filters, a short opacity fade only.
  import { onMount, tick } from 'svelte';
  import { snapshot } from '../lib/ws.js';
  import { renderOpenLpTags } from '../lib/formatTags.js';
  import { fitLines, parseObsOptions, slideHasWords } from '../lib/obs.js';
  import ItemLayer from '../components/ItemLayer.svelte';
  import { capsForItem } from '../lib/caps.js';
  import { slideTransition } from '../lib/slideTransition.js';

  let {
    /** A named output's lower-third settings (src/outputs.rs), instead of the address's. */
    options = null,
    /** The overlays this output shows were picked on the server: draw them all, not only
        those marked "also on /obs". */
    outputOverlays = false
  } = $props();
  // Read once: a named output's page draws this anew (keyed) when its settings change.
  // svelte-ignore state_referenced_locally
  const opts = options ?? parseObsOptions(location.search);

  onMount(() => {
    // OBS needs a truly transparent page: html, body and the app's mount point all have the
    // console's dark background in app.css. index.html already set this class before the first
    // paint; this is for a page that came here without loading /obs itself.
    document.documentElement.classList.add('ow-transparent');
  });

  let layers = $derived($snapshot?.layers);
  let settings = $derived($snapshot?.settings);
  let mask = $derived(layers?.mask || 'normal');
  let item = $derived(layers?.slide?.item);
  let slideIdx = $derived(layers?.slide?.slide_index ?? 0);
  let slide = $derived(item?.slides?.[slideIdx] ?? null);
  // Blank to black / theme / desktop and "hide text" all clear the stream too.
  let visible = $derived(mask === 'normal' && slideHasWords(item, slide));
  let isBible = $derived(item?.kind === 'bible');
  let reference = $derived(opts.ref && isBible ? slide?.verse_ref || '' : '');
  let allCaps = $derived(capsForItem(settings?.all_caps ?? false, item));
  // Over a camera picture the words only fade, whatever the projector does; in the same time.
  let transition = $derived(slideTransition(settings));
  // Overlays marked "also on /obs", on a 1920x1080 stage scaled to the page. Black and Desktop
  // hide them as they hide the projector picture; Clear and Theme keep them.
  let ovSnap = $derived($snapshot?.overlays);
  let obsOverlays = $derived(mask === 'black' || mask === 'desktop' ? [] : (ovSnap?.active ?? []).filter((o) => outputOverlays || o.obs));
  let clockOffset = $derived(ovSnap?.now_ms ? ovSnap.now_ms - Date.now() : 0);
  let vw = $state(1920);
  let vh = $state(1080);
  let stageScale = $derived(Math.min(vw / 1920, vh / 1080) || 1);

  let html = $derived(
    visible ? renderOpenLpTags(fitLines(slide.text, opts.lines).join('\n'), settings?.custom_format_tags ?? []) : ''
  );

  // Root classes users can target from OBS's Custom CSS.
  const rootClass = [
    'ow-obs',
    `ow-obs--${opts.pos}`,
    `ow-obs--${opts.align}`,
    opts.box ? 'ow-obs--box' : 'ow-obs--outline'
  ].join(' ');
  const rootStyle = opts.size != null ? `--ow-size: ${opts.size}vh;` : '';

  // A long slide shrinks to fit: at most 45% of the height for a lower/upper third (90% in
  // the middle), and with ?lines=N at most N lines on screen. Measured once per slide; only
  // a slide that doesn't fit at full size costs a few more layouts (a short binary search).
  let band = $state(null);
  let textEl = $state(null);
  let fit = $state(1);
  let fitRun = 0;

  function fits() {
    if (!band || !textEl) return true;
    const max = window.innerHeight * (opts.pos === 'middle' ? 0.9 : 0.45);
    if (band.scrollHeight > max) return false;
    if (!opts.lines) return true;
    const lineHeight = parseFloat(getComputedStyle(textEl).lineHeight) || 1;
    return Math.round(textEl.getBoundingClientRect().height / lineHeight) <= opts.lines;
  }

  async function fitNow() {
    const run = ++fitRun;
    fit = 1;
    await tick();
    if (run !== fitRun || fits()) return;
    let lo = 0.3;
    let hi = 1;
    for (let i = 0; i < 7; i++) {
      fit = (lo + hi) / 2;
      await tick();
      if (run !== fitRun) return;
      if (fits()) lo = fit;
      else hi = fit;
    }
    fit = lo;
  }

  $effect(() => {
    void html;
    void reference;
    void allCaps;
    fitNow();
  });
</script>

<svelte:window bind:innerWidth={vw} bind:innerHeight={vh} />

<div class={[rootClass, isBible && 'ow-obs--bible', allCaps && 'ow-obs--caps']} style={rootStyle}>
  {#if visible && html}
    {#key html + reference + allCaps}
      <div class={['ow-obs-band', transition && 'ow-obs-fade']} bind:this={band} style="{fit < 1 ? `--ow-fit: ${fit};` : ''}{transition ? `--ow-fade: ${transition.ms}ms;` : ''}">
        {#if reference}
          <div class="ow-obs-ref">{reference}</div>
        {/if}
        <div class="ow-obs-text" bind:this={textEl}>{@html html}</div>
      </div>
    {/key}
  {/if}
</div>

<!-- Overlays paint over the lyrics, as on the projector (SlideCanvas draws them above the
     slide text). -->
{#if obsOverlays.length}
  <div class="ow-obs-overlays">
    <div class="ow-obs-stage" style="transform: translate(-50%, -50%) scale({stageScale});">
      {#each obsOverlays as o (o.id)}
        <ItemLayer items={o.items} since={o.since_ms} offset={clockOffset} scale={stageScale} hideWhenDone={o.hide_when_done} />
      {/each}
    </div>
  </div>
{/if}

<style>
  .ow-obs-overlays {
    position: fixed;
    inset: 0;
    z-index: 1;
    overflow: hidden;
    pointer-events: none;
  }
  .ow-obs-stage {
    position: absolute;
    left: 50%;
    top: 50%;
    width: 1920px;
    height: 1080px;
    transform-origin: center center;
  }

  /* Everything in :where(), so any rule in OBS's Custom CSS wins over these. */
  :global {
    :where(.ow-obs) {
      --ow-size: 5.2vh;
      --ow-fit: 1;
      --ow-font: 'Segoe UI', 'Helvetica Neue', Arial, 'Noto Sans', sans-serif;
      --ow-color: #ffffff;
      --ow-ref-color: #ffffff;
      --ow-outline-color: #000000;
      --ow-box-bg: rgba(0, 0, 0, 0.78);
      position: fixed;
      inset: 0;
      display: flex;
      flex-direction: column;
      align-items: center;
      justify-content: flex-end;
      padding: 6vh 5vw;
      box-sizing: border-box;
      overflow: hidden;
      background: transparent;
      font-family: var(--ow-font);
      pointer-events: none;
    }
    :where(.ow-obs--top) {
      justify-content: flex-start;
    }
    :where(.ow-obs--middle) {
      justify-content: center;
    }
    :where(.ow-obs--left) {
      align-items: flex-start;
      text-align: left;
    }
    :where(.ow-obs--right) {
      align-items: flex-end;
      text-align: right;
    }
    :where(.ow-obs--center) {
      text-align: center;
    }

    :where(.ow-obs-band) {
      max-width: 100%;
      font-size: calc(var(--ow-size) * var(--ow-fit));
      color: var(--ow-color);
    }
    :where(.ow-obs-text) {
      font-weight: 700;
      line-height: 1.22;
      text-wrap: balance;
      overflow-wrap: break-word;
    }
    :where(.ow-obs-ref) {
      font-size: 0.62em;
      font-weight: 700;
      letter-spacing: 0.02em;
      color: var(--ow-ref-color);
      margin-bottom: 0.25em;
    }
    :where(.ow-obs--caps .ow-obs-text) {
      text-transform: uppercase;
    }
    :where(.ow-obs-text sup) {
      font-size: 0.6em;
      line-height: 0;
    }

    /* Default look: no box, a crisp dark outline (unblurred shadows, cheap to draw), so the
       words read on any picture. */
    :where(.ow-obs--outline .ow-obs-band) {
      text-shadow:
        -0.045em 0 0 var(--ow-outline-color),
        0.045em 0 0 var(--ow-outline-color),
        0 -0.045em 0 var(--ow-outline-color),
        0 0.045em 0 var(--ow-outline-color),
        -0.032em -0.032em 0 var(--ow-outline-color),
        0.032em -0.032em 0 var(--ow-outline-color),
        -0.032em 0.032em 0 var(--ow-outline-color),
        0.032em 0.032em 0 var(--ow-outline-color),
        0.05em 0.07em 0 rgba(0, 0, 0, 0.6);
    }

    /* ?box=1: a solid dark band across the screen. */
    :where(.ow-obs--box) {
      padding-left: 0;
      padding-right: 0;
    }
    :where(.ow-obs--box .ow-obs-band) {
      width: 100%;
      box-sizing: border-box;
      background: var(--ow-box-bg);
      padding: 0.45em 5vw 0.5em;
    }

    :where(.ow-obs-fade) {
      animation: ow-obs-fade var(--ow-fade, 200ms) ease-out;
    }
    @keyframes ow-obs-fade {
      from {
        opacity: 0;
      }
    }
  }
</style>
