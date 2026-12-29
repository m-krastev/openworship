<script>
  import { onMount } from 'svelte';
  import { renderOpenLpTags } from '../lib/formatTags.js';
  import { pictureUrl } from '../lib/api.js';
  import { cssUrl } from '../lib/cssUrl.js';
  import ItemLayer from './ItemLayer.svelte';
  import WebPageLayer from './WebPageLayer.svelte';
  import { footerBoxStyle, footerShown, mainBoxStyle } from '../lib/slideText.js';
  import { renderBalancedLines } from '../lib/balancedLines.js';
  import { capsForSlide } from '../lib/caps.js';
  import { pictures } from '../lib/pictures.js';
  import { clear, enter, fade, leave, settle, stay, steps } from '../lib/slideTransition.js';

  let {
    slide = null,
    theme = null,
    media = null,
    /** Live: { v } of the picture in place of the theme's background (OpenLP's "Replace Background"). */
    liveBackground = null,
    propsLayer = null,
    mask = 'normal',
    allCaps = false,
    customFormatTags = [],
    /** How a slide gives way to the next (lib/slideTransition.js); null = at once. `back`: to an
        earlier slide. */
    transition = null,
    back = false,
    showProps = true,
    /** True on the real projector output: masks show nothing there, only in operator previews. */
    isOutput = false,
    /** OpenLP alert look: { location: top|middle|bottom, background, color, size } */
    alertStyle = null,
    /** Colour around a picture slide that doesn't fill the screen (OpenLP Images setting). */
    imageBackground = '#000000',
    /** Items on this slide (src/overlays.rs): { items, since } (since: server ms, or null). */
    slideItems = null,
    /** Overlays that are on: [{ id, items, since_ms, hide_when_done }]. They stay up when the
        text is cleared or blanked to the theme; Black (and Desktop on the projector) covers them. */
    overlays = null,
    /** Server clock minus this page's clock (ms). */
    clockOffset = 0,
    /** Settings > "Even out wrapped lines": text-wrap: balance per written line (lib/balancedLines.js). */
    balanceLines = false,
    /** Optional slide position string like "2/5" when "Include slide number in footer" is on. */
    slideNumber = null,
    /** Uploaded logo filename (served from /api/settings/logo) and its background color. */
    logoImage = null,
    logoBackground = '#000000',
    /** The slide is a web page: { url, title, shown, zoom }. The projector loads it, every other canvas
        draws its name and address. Not `shown`: only the background. */
    page = null,
    /** A named output's own background (src/outputs.rs): 'transparent' or a colour instead of
        the theme's, also under Black. null = the theme's, as always. */
    background = null,
    /** What is likely shown next: { background: a theme's bg_url, picture: a slide's image }. */
    ahead = null
  } = $props();

  let alertCss = $derived.by(() => {
    const a = alertStyle || {};
    const loc = a.location || 'bottom';
    const pos =
      loc === 'top' ? 'top: 0;' : loc === 'middle' ? 'top: 50%; transform: translateY(-50%);' : 'bottom: 0;';
    return `${pos} background: ${a.background || '#660000'}; color: ${a.color || '#ffffff'}; font-size: ${a.size || 40}pt;`;
  });

  let wrapperEl = $state(null);
  let scale = $state(1);
  let measured = $state(false);
  let nowMs = $state(Date.now());

  onMount(() => {
    const updateScale = () => {
      if (!wrapperEl) return;
      const rect = wrapperEl.getBoundingClientRect();
      if (rect.width > 0 && rect.height > 0) {
        scale = Math.min(rect.width / 1920, rect.height / 1080);
        measured = true;
      }
    };
    updateScale();
    const ro = new ResizeObserver(updateScale);
    if (wrapperEl) ro.observe(wrapperEl);
    return () => ro.disconnect();
  });

  // The clock only ticks while a countdown is shown: no timer waking every canvas otherwise.
  let countdownTarget = $derived(showProps ? propsLayer?.countdown_target || null : null);
  $effect(() => {
    if (!countdownTarget) return;
    nowMs = Date.now();
    const id = setInterval(() => {
      nowMs = Date.now();
    }, 250);
    return () => clearInterval(id);
  });

  const MASK_MS = 200; // Black fades in and out
  // Black (and Desktop on the projector) covers the slide, which stays under it: it goes and comes
  // back whole. Not on a transparent output, where it can be seen through.
  let covered = $derived(mask === 'black' || (mask === 'desktop' && isOutput));
  let hidden = $derived(covered && background === 'transparent');
  let cover = $derived(mask === 'normal' ? '' : covered && background !== 'transparent' ? 'black' : 'blank');
  let showSlide = $derived(cover !== 'blank' && slide != null && !page);
  const renderText = (text) => (balanceLines ? renderBalancedLines(text, customFormatTags) : renderOpenLpTags(text, customFormatTags));
  let renderedHtml = $derived(renderText(slide?.text || ''));
  // Dual Bible: second version rendered in a second column (OpenLP's side-by-side layout).
  let renderedSecondHtml = $derived(slide?.second_text != null ? renderText(slide.second_text) : null);

  // Image and presentation slides: the picture, fitted whole on the image background colour
  // (or on the Images theme's background when one is set).
  let isPicture = $derived(!!slide?.image);

  let bgKind = $derived.by(() => {
    if (isPicture && !theme) return 'solid';
    if (theme) {
      if (theme.background_type === 'image' && theme.bg_url) return 'image';
      if (theme.background_type === 'video' && theme.bg_url) return 'video';
      if (theme.background_type === 'gradient') return 'gradient';
      return 'solid';
    }
    return media?.kind || 'gradient';
  });

  // Ask the server for a scaled-down copy of the theme picture: photos in OpenLP themes are
  // often 10+ megapixels, and decoding those even for a small preview costs ~50 MB each (and
  // time on old laptops). Two fixed sizes: previews, and a 1080p projector.
  const BG_WIDTHS = [960, 1920];
  let bgWidth = $derived.by(() => {
    if (!measured) return 0;
    const px = Math.ceil(1920 * scale * (typeof window !== 'undefined' ? window.devicePixelRatio || 1 : 1));
    return BG_WIDTHS.find((w) => w >= px) ?? null;
  });

  const sizedBackground = (url) => (bgWidth ? `${url}${url.includes('?') ? '&' : '?'}w=${bgWidth}` : url);
  let bgValue = $derived.by(() => {
    if (isPicture && !theme) return imageBackground || '#000000';
    if (theme) {
      if (theme.background_type === 'image' && theme.bg_url) {
        if (bgWidth === 0) return ''; // not laid out yet: don't fetch the full-size picture
        return sizedBackground(theme.bg_url);
      }
      if (theme.background_type === 'image' || theme.background_type === 'video') {
        return theme.bg_url || theme.background_color;
      }
      if (theme.background_type === 'gradient') {
        const dir =
          theme.background_direction === 'horizontal'
            ? '90deg'
            : theme.background_direction === 'leftTop'
              ? '135deg'
              : theme.background_direction === 'leftBottom'
                ? '45deg'
                : '180deg';
        if (theme.background_direction === 'circular') {
          return `radial-gradient(circle, ${theme.background_start_color}, ${theme.background_end_color})`;
        }
        return `linear-gradient(${dir}, ${theme.background_start_color}, ${theme.background_end_color})`;
      }
      return theme.background_color || '#000000';
    }
    return media?.value || 'radial-gradient(ellipse at 30% 20%, #1b2a4a 0%, #0b1020 65%, #05070e 100%)';
  });

  // The background that is on stays until the next one is loaded and decoded: never black between
  // two songs. Before the first one: the theme's colour.
  // The same for one that can't be loaded, or that changed under Black: the last one is long gone then.
  let bgCame = $state({ src: '', ok: false });
  let last = null;
  let bgCover = '';
  let shownBg = $derived.by(() => {
    const came = bgCame.src === bgValue;
    if (bgKind !== 'image' || pictures.has(bgValue) || (came && bgCame.ok)) last = { kind: bgKind, value: bgValue };
    else if (!last || (last.value !== bgValue && (came || cover === 'black' || bgCover === 'black'))) last = { kind: 'solid', value: theme?.background_color || '#000000' };
    bgCover = cover;
    return last;
  });
  $effect(() => {
    const src = bgValue;
    if (bgKind !== 'image' || !src || background) return;
    return pictures.want(src, (ok) => (bgCame = { src, ok }));
  });
  // Then the next one, so that it is there when it is asked for.
  // (Only the addresses count: `ahead` is a new object with everything the server says, and one that
  // can't be loaded would be asked for each time.)
  let nextBackground = $derived(ahead?.background && bgWidth !== 0 && !background ? sizedBackground(ahead.background) : '');
  let nextPicture = $derived(ahead?.picture && picWidth ? pictureUrl(ahead.picture, picWidth) : '');
  $effect(() => {
    if (nextBackground) pictures.get(nextBackground, { keep: true });
  });
  $effect(() => {
    if (nextPicture) pictures.get(nextPicture, { keep: true });
  });

  // The picture comes from the server scaled to one of a few fixed widths and cached there, so
  // neither the console nor the projector ever decodes a multi-megapixel original.
  const PIC_WIDTHS = [960, 1280, 1920];
  let picWidth = $derived.by(() => {
    if (!measured) return 0;
    const px = Math.ceil(1920 * scale * (typeof window !== 'undefined' ? window.devicePixelRatio || 1 : 1));
    return PIC_WIDTHS.find((w) => w >= px) ?? 1920;
  });
  let wantedPicture = $derived(isPicture && picWidth ? pictureUrl(slide.image, picWidth) : '');
  // Keep showing the current picture until the next one is loaded and decoded: no black flash
  // between pictures on the projector. (Not one that was hidden meanwhile.)
  let pictureCame = $state({ src: '', ok: false });
  let lastPicture = '';
  let pictureCover = '';
  let shownPicture = $derived.by(() => {
    const came = pictureCame.src === wantedPicture;
    if (!wantedPicture || (came && !pictureCame.ok)) lastPicture = '';
    else if (came || pictures.has(wantedPicture)) lastPicture = wantedPicture;
    else if (lastPicture !== wantedPicture && (cover || pictureCover)) lastPicture = '';
    pictureCover = cover;
    return lastPicture;
  });
  $effect(() => {
    const src = wantedPicture;
    if (src) return pictures.want(src, (ok) => (pictureCame = { src, ok }));
  });

  // A replaced live background, sized like a theme's picture. The background that is on stays
  // until the picture is loaded and decoded, and for good if it can't be: never black.
  let wantedBackground = $derived.by(() => {
    if (!liveBackground || isPicture || background || bgWidth === 0) return '';
    return `/api/live/background?v=${encodeURIComponent(liveBackground.v)}${bgWidth ? `&w=${bgWidth}` : ''}`;
  });
  let loadedBackground = $state('');
  $effect(() => {
    const src = wantedBackground;
    if (!src) {
      loadedBackground = '';
      return;
    }
    return pictures.want(src, (ok) => (loadedBackground = ok ? src : ''));
  });
  // Read together with what is wanted now, so another item never shows for a moment on the
  // picture of the one before.
  let shownBackground = $derived(wantedBackground ? loadedBackground : '');

  let backdrop = $derived(shownBackground ? { kind: 'image', value: shownBackground } : shownBg);

  let mainBox = $derived(mainBoxStyle(theme, { caps: capsForSlide(allCaps, slide) }));

  let footerText = $derived.by(() => {
    const base = slide?.footer || '';
    if (!slideNumber) return base;
    return base ? `${base} (${slideNumber})` : slideNumber;
  });

  let footerBox = $derived(footerBoxStyle(theme));

  // What is on the screen, numbered (lib/slideTransition.js).
  const [backdrops, slides, footers, itemLayers] = [steps(), steps(), steps(), steps()];
  let backdropNow = $derived(backdrops(`${backdrop.kind} ${backdrop.value}`, transition, false, cover === 'black' ? cover : ''));
  let slideNow = $derived.by(() => {
    const picture = shownPicture; // (read also while it is hidden: it must know that it was)
    const key = !showSlide ? '' : isPicture ? picture : `text ${slide.id}-${slide.text}-${allCaps}`;
    return slides(key, transition, back, cover);
  });
  let showWords = $derived(showSlide && !isPicture);
  let footerNow = $derived(footers(showWords && footerShown(theme, footerText) ? footerText : '', transition, false, cover));
  // (By what they are: each verse has its own copies of the same ones.)
  let itemsKey = $derived(slideItems?.items?.length ? JSON.stringify(slideItems.items.map(({ id: _, ...item }) => item)) : '');
  let itemsNow = $derived(itemLayers(showWords ? itemsKey : '', transition, false, cover));

  // Words come back, or others in their place, that have no footer or items: the hidden ones' are gone.
  let coverWas = '';
  $effect(() => {
    if (coverWas === 'blank' && !cover) {
      if (!footerNow.key) clear(stageEl, 'footer-box');
      if (!itemsNow.key) clear(stageEl, 'slide-items');
    }
    coverWas = cover;
  });

  // A change that was still going on when Black came is over by the time Black goes.
  let stageEl = $state(null);
  $effect(() => {
    if (cover !== 'black') return;
    const id = setTimeout(() => settle(stageEl), MASK_MS);
    return () => clearTimeout(id);
  });

  let countdownText = $derived.by(() => {
    if (!countdownTarget) return null;
    const target = Date.parse(countdownTarget);
    if (Number.isNaN(target)) return null;
    const diff = Math.max(0, Math.floor((target - nowMs) / 1000));
    const m = Math.floor(diff / 60);
    const s = diff % 60;
    return `${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
  });
</script>

<div class="canvas-wrapper" bind:this={wrapperEl} style={background ? `background: ${background};` : ''}>
  <div class="stage-1080p" bind:this={stageEl} style="--mask-ms: {MASK_MS}ms; transform: translate(-50%, -50%) scale({scale});{background ? ` background: ${background};` : ''}">
    <!-- Layer 1: Background / Theme -->
    {#if !background}
      <!-- (A named output's own background: no theme picture or video to load at all.) -->
      {#key backdropNow.n}
        <div class="backdrop" in:fade={{ how: backdropNow.how }} out:stay={{ how: backdropNow.how }}>
          {#if backdrop.kind === 'image'}
            <div class="bg-layer bg-image" class:bg-replaced={!!shownBackground} style="background-image: {cssUrl(backdrop.value)};"></div>
          {:else if backdrop.kind === 'video' && isOutput}
            <video class="bg-layer bg-video" src={backdrop.value} autoplay loop muted playsinline></video>
          {:else if backdrop.kind === 'video'}
            <!-- Operator previews show the video's first frame, not the playing video: decoding the
                 same video two or three times over (Preview, Live, projector) is too much for an old
                 laptop. OpenLP's previews don't play theme videos either (they show a plain colour). -->
            <video class="bg-layer bg-video" src={backdrop.value} preload="metadata" muted playsinline></video>
          {:else}
            <div class="bg-layer" style="background: {backdrop.value};"></div>
          {/if}
        </div>
      {/key}
    {/if}

    <!-- Scrim: over the default background (no OpenLP theme) or a replaced live background -->
    {#if !background && (!theme || shownBackground) && !isPicture && media?.scrim && mask !== 'black' && (media?.dim ?? 0) > 0}
      <div class="scrim-layer" style="background: rgba(0, 0, 0, {media.dim});"></div>
    {/if}

    {#if mask === 'normal' && slide && page?.shown}<WebPageLayer {page} {isOutput} {scale} />{/if}

    <!-- Layer 2: the slide -->
    {#key slideNow.n}
      {#if slideNow.key && isPicture}
        <!-- Images / Presentations -->
        <img class="slide-picture" src={shownPicture} alt="" in:enter|global={slideNow} out:leave|global={{ ...slideNow, picture: true }} />
      {:else if slideNow.key}
        <!-- Text (exact 1920x1080 OpenLP coordinates) -->
        <div class="main-box" style={mainBox} in:enter|global={slideNow} out:leave|global={slideNow}>
          {#if renderedSecondHtml != null}
            <div class="main-text dual" class:balanced={balanceLines}>
              <div>{@html renderedHtml}</div>
              <div>{@html renderedSecondHtml}</div>
            </div>
          {:else}
            <div class="main-text" class:balanced={balanceLines}>{@html renderedHtml}</div>
          {/if}
        </div>
      {/if}
    {/key}
    {#key footerNow.n}
      {#if footerNow.key}
        <div class="footer-box" style={footerBox} in:fade|global={footerNow} out:fade|global={footerNow}>{footerText}</div>
      {/if}
    {/key}
    <!-- Items placed on this slide (they belong to its text: hidden with it) -->
    {#key itemsNow.n}
      {#if itemsNow.key}
        <div class="slide-items" in:fade|global={itemsNow} out:fade|global={itemsNow}>
          <ItemLayer items={slideItems.items} since={slideItems.since} offset={clockOffset} {scale} z={2} />
        </div>
      {/if}
    {/key}

    <!-- Layer 3: Props -->
    {#if showProps && mask !== 'black' && !hidden}
      {#if propsLayer?.logo_visible}
        {#if logoImage}
          <div class="prop-logo-screen" style="background: {logoBackground || '#000000'};">
            <img src={`/api/settings/logo?v=${encodeURIComponent(logoImage)}`} alt="" />
          </div>
        {:else}
          <div class="prop-logo">{propsLayer.logo_text || 'OpenWorship'}</div>
        {/if}
      {/if}
      {#if countdownText}
        <div class="prop-countdown">
          <div class="cd-label">{propsLayer.countdown_label || 'Starting in'}</div>
          <div class="cd-time">{countdownText}</div>
        </div>
      {/if}
      {#if propsLayer?.alert_text}
        <div class="prop-alert" style={alertCss}>{propsLayer.alert_text}</div>
      {/if}
    {/if}

    <!-- Overlays: above the slide and its props, below alerts; under the black mask. -->
    {#if overlays?.length && !hidden}
      {#each overlays as ov (ov.id)}
        <ItemLayer items={ov.items} since={ov.since_ms} offset={clockOffset} {scale} hideWhenDone={ov.hide_when_done} z={3} />
      {/each}
    {/if}

    <!-- Layer 4: Black / Desktop Mask -->
    <!-- A browser page can't reveal the OS desktop, so on the projector "desktop" hides
         everything (like black) while staying fullscreen; previews show a label for the operator. -->
    <div class="black-mask" class:active={covered} style={background ? `background: ${background};` : ''}></div>
    {#if mask === 'desktop' && !isOutput}
      <div class="desktop-mask">DESKTOP</div>
    {/if}
  </div>
</div>

<style>
  .canvas-wrapper {
    position: relative;
    width: 100%;
    height: 100%;
    overflow: hidden;
    background: #000;
    user-select: none;
  }

  .stage-1080p {
    position: absolute;
    left: 50%;
    top: 50%;
    width: 1920px;
    height: 1080px;
    transform-origin: center center;
    overflow: hidden;
    background: #000;
  }

  .main-text.dual {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 40px;
    width: 100%;
  }

  .backdrop,
  .bg-layer,
  .scrim-layer,
  .black-mask {
    position: absolute;
    inset: 0;
  }

  .bg-image {
    background-size: cover;
    background-position: center;
  }

  .slide-items {
    position: absolute;
    inset: 0;
    z-index: 2;
  }
  .slide-picture {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: contain;
    z-index: 2;
  }
  .bg-video {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .main-box {
    position: absolute;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    z-index: 2;
    word-wrap: break-word;
  }

  .main-inner {
    width: 100%;
    max-height: 100%;
  }


  .main-text {
    width: 100%;
  }
  /* "Even out wrapped lines": each written line is a block of its own, balanced on its own
     (Chromium 114+; elsewhere it wraps as before). */
  .main-text.balanced :global(.ow-line) {
    text-wrap: balance;
  }

  /* Verse numbers ({su}): raised with relative positioning and no line height, so a line that
     starts a verse is exactly as tall as the others (the slide splitter measures even lines). */
  .main-box :global(sup) {
    font-size: 0.75em;
    line-height: 0;
    vertical-align: baseline;
    position: relative;
    top: -0.45em;
  }

  /* A flex column like OpenLP's .footer, so the theme's vertical footer alignment works. */
  .footer-box {
    position: absolute;
    z-index: 2;
    overflow: hidden;
    display: flex;
    flex-direction: column;
  }

  .prop-logo-screen {
    position: absolute;
    inset: 0;
    z-index: 4;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 48px;
  }
  .prop-logo-screen img {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
  }

  .prop-logo {
    position: absolute;
    top: 36px;
    right: 54px;
    z-index: 3;
    font-size: 28pt;
    font-weight: 800;
    color: rgba(255, 255, 255, 0.8);
    text-shadow: 0 3px 12px rgba(0, 0, 0, 0.85);
  }

  .prop-countdown {
    position: absolute;
    inset: 0;
    z-index: 3;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 24px;
    pointer-events: none;
  }

  .cd-label {
    font-size: 40pt;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.9);
    text-transform: uppercase;
    letter-spacing: 0.14em;
    text-shadow: 0 4px 16px rgba(0, 0, 0, 0.85);
  }

  .cd-time {
    font-size: 160pt;
    font-weight: 800;
    font-variant-numeric: tabular-nums;
    color: #ffffff;
    text-shadow: 0 8px 36px rgba(0, 0, 0, 0.9);
  }

  /* OpenLP draws alerts as a full-width band at the top, middle or bottom of the screen. */
  .prop-alert {
    position: absolute;
    left: 0;
    right: 0;
    z-index: 4;
    padding: 14px 40px;
    text-align: center;
    font-weight: 700;
    line-height: 1.2;
  }

  .black-mask {
    background: #000;
    opacity: 0;
    pointer-events: none;
    z-index: 10;
    transition: opacity var(--mask-ms) ease;
  }
  .black-mask.active {
    opacity: 1;
  }
  .desktop-mask {
    position: absolute;
    inset: 0;
    z-index: 11;
    background: rgba(15, 23, 42, 0.85);
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 64pt;
    font-weight: 800;
    letter-spacing: 0.14em;
    color: rgba(255, 255, 255, 0.45);
  }
</style>
