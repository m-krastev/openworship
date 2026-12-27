<script>
  import { onMount } from 'svelte';
  import { renderOpenLpTags } from '../lib/formatTags.js';
  import { pictureUrl } from '../lib/api.js';
  import { cssUrl } from '../lib/cssUrl.js';
  import ItemLayer from './ItemLayer.svelte';
  import WebPageLayer from './WebPageLayer.svelte';
  import { footerAlignCss } from '../lib/themeAlign.js';
  import { renderBalancedLines } from '../lib/balancedLines.js';
  import { capsForSlide } from '../lib/caps.js';
  import { pictures } from '../lib/pictures.js';
  import { enter, fade, leave, stay } from '../lib/slideTransition.js';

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

  // Exact OpenLP _buildTextOutline + _buildTextShadow from openlp/core/display/html/display.js
  function buildOpenLpTextShadow(outline, outlineSize, outlineColor, shadow, shadowSize, shadowColor) {
    const shadows = [];
    const oSize = outline ? Math.min(Math.max(0, outlineSize || 0), 8) : 0;
    if (outline && oSize > 0) {
      for (let i = -oSize; i <= oSize; i++) {
        for (let j = -oSize; j <= oSize; j++) {
          if (i === 0 && j === 0) continue;
          shadows.push(`${outlineColor || '#000000'} ${i}pt ${j}pt 0pt`);
        }
      }
    }
    if (shadow && (shadowSize || 0) > 0) {
      const offset = shadowSize;
      const from = -oSize + offset;
      const to = oSize + offset;
      for (let i = from; i <= to; i++) {
        for (let j = from; j <= to; j++) {
          shadows.push(`${shadowColor || '#000000'} ${i}pt ${j}pt 0pt`);
        }
      }
    }
    return shadows.join(', ');
  }

  let showText = $derived(mask === 'normal' && slide != null);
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
  let arrived = $state(0);
  let last = null;
  let shownBg = $derived.by(() => {
    void arrived;
    if (bgKind === 'image' && !pictures.has(bgValue)) return last ?? { kind: 'solid', value: theme.background_color || '#000000' };
    return (last = { kind: bgKind, value: bgValue });
  });
  $effect(() => {
    if (bgKind !== 'image' || !bgValue) return;
    pictures.get(bgValue, { first: true, keep: true }).then(() => (arrived += 1));
  });
  // Then the next one, so that it is there when it is asked for.
  $effect(() => {
    if (ahead?.background && bgWidth !== 0) pictures.get(sizedBackground(ahead.background), { keep: true });
    if (ahead?.picture && picWidth) pictures.get(pictureUrl(ahead.picture, picWidth), { keep: true });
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
  // between pictures on the projector.
  let shownPicture = $state('');
  $effect(() => {
    const src = wantedPicture;
    if (!src) {
      shownPicture = '';
      return;
    }
    pictures.get(src, { first: true, keep: true }).then(() => {
      if (wantedPicture === src) shownPicture = src;
    });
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
    pictures.get(src, { first: true, keep: true }).then((ok) => {
      if (wantedBackground === src) loadedBackground = ok ? src : '';
    });
  });
  // Read together with what is wanted now, so another item never shows for a moment on the
  // picture of the one before.
  let shownBackground = $derived(wantedBackground ? loadedBackground : '');

  let backdrop = $derived(shownBackground ? { kind: 'image', value: shownBackground } : shownBg);

  // Exact OpenLP main text box geometry (1920x1080 reference canvas)
  let mainBoxStyle = $derived.by(() => {
    const x = theme ? theme.font_main_x : 80;
    const y = theme ? theme.font_main_y : 60;
    const w = theme && theme.font_main_width > 0 ? theme.font_main_width : 1760;
    const h = theme && theme.font_main_height > 0 ? theme.font_main_height : 920;

    const hAlign = !theme
      ? 'center'
      : theme.horizontal_align === 0
        ? 'left'
        : theme.horizontal_align === 1
          ? 'right'
          : theme.horizontal_align === 3
            ? 'justify'
            : 'center';

    const vJustify = !theme
      ? 'center'
      : theme.vertical_align === 0
        ? 'flex-start'
        : theme.vertical_align === 2
          ? 'flex-end'
          : 'center';

    const fontFamily = theme ? `"${theme.font_main_name}", Arial, sans-serif` : 'Arial, sans-serif';
    const fontSizePt = theme ? theme.font_main_size : 54;
    const fontColor = theme ? theme.font_main_color : '#FFFFFF';
    const fontWeight = !theme || theme.font_main_bold ? 700 : 400;
    const fontStyle = theme?.font_main_italics ? 'italic' : 'normal';
    const lineHeightPct = theme ? 100 + (theme.font_main_line_adjustment || 0) : 120;
    const letterSpacing = theme ? `${theme.font_main_letter_adjustment || 0}px` : '0px';

    const textShadow = theme
      ? buildOpenLpTextShadow(
          theme.font_main_outline,
          theme.font_main_outline_size,
          theme.font_main_outline_color,
          theme.font_main_shadow,
          theme.font_main_shadow_size,
          theme.font_main_shadow_color
        )
      : '0 4px 18px rgba(0,0,0,0.9), 0 2px 4px rgba(0,0,0,0.95)';

    return [
      `left: ${x}px`,
      `top: ${y}px`,
      `width: ${w}px`,
      `height: ${h}px`,
      `justify-content: ${vJustify}`,
      `text-align: ${hAlign}`,
      `font-family: ${fontFamily}`,
      `font-size: ${fontSizePt}pt`,
      `color: ${fontColor}`,
      `font-weight: ${fontWeight}`,
      `font-style: ${fontStyle}`,
      `line-height: ${lineHeightPct}%`,
      `letter-spacing: ${letterSpacing}`,
      textShadow ? `text-shadow: ${textShadow}` : '',
      capsForSlide(allCaps, slide) ? 'text-transform: uppercase' : ''
    ]
      .filter(Boolean)
      .join('; ');
  });

  let footerText = $derived.by(() => {
    const base = slide?.footer || '';
    if (!slideNumber) return base;
    return base ? `${base} (${slideNumber})` : slideNumber;
  });

  // Exact OpenLP footer visibility & box geometry:
  // If theme hides footer via font_footer_size === 0, height === 0, width === 0, or y >= 1080 -> DO NOT SHOW!
  let showFooter = $derived.by(() => {
    if (!footerText) return false;
    if (!theme) return true;
    if (theme.font_footer_size <= 0) return false;
    if (theme.font_footer_override && (theme.font_footer_height <= 0 || theme.font_footer_width <= 0)) {
      return false;
    }
    if (theme.font_footer_y >= 1080 || theme.font_footer_y + Math.max(theme.font_footer_height, 1) <= 0) {
      return false;
    }
    return true;
  });

  let footerBoxStyle = $derived.by(() => {
    if (!theme) {
      return 'left: 40px; top: 1000px; width: 1840px; height: 60px; font-size: 16pt; color: rgba(255,255,255,0.75); text-align: center;';
    }
    const textShadow = buildOpenLpTextShadow(
      theme.font_footer_outline,
      theme.font_footer_outline_size,
      theme.font_footer_outline_color,
      theme.font_footer_shadow,
      theme.font_footer_shadow_size,
      theme.font_footer_shadow_color
    );
    return [
      `left: ${theme.font_footer_x}px`,
      `top: ${theme.font_footer_y}px`,
      `width: ${theme.font_footer_width > 0 ? theme.font_footer_width : 1900}px`,
      `height: ${theme.font_footer_height > 0 ? theme.font_footer_height : 80}px`,
      `font-family: "${theme.font_footer_name}", Arial, sans-serif`,
      `font-size: ${theme.font_footer_size}pt`,
      `color: ${theme.font_footer_color}`,
      `font-weight: ${theme.font_footer_bold ? 700 : 400}`,
      `font-style: ${theme.font_footer_italics ? 'italic' : 'normal'}`,
      ...footerAlignCss(theme),
      textShadow ? `text-shadow: ${textShadow}` : ''
    ]
      .filter(Boolean)
      .join('; ');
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
  <div class="stage-1080p" style="transform: translate(-50%, -50%) scale({scale});{background ? ` background: ${background};` : ''}">
    <!-- Layer 1: Background / Theme -->
    {#if !background}
      <!-- (A named output's own background: no theme picture or video to load at all.) -->
      {#key `${backdrop.kind} ${backdrop.value}`}
        <div class="backdrop" in:fade={{ how: transition }} out:stay={{ how: transition }}>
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

    {#if showText && page}
      {#if page.shown}<WebPageLayer {page} {isOutput} {scale} />{/if}
    <!-- Layer 2a: Picture slide (Images / Presentations) -->
    {:else if showText && isPicture}
      {#if shownPicture}
        {#key shownPicture}
          <img class="slide-picture" src={shownPicture} alt="" in:enter|global={{ how: transition, back }} out:leave|global={{ how: transition, back, picture: true }} />
        {/key}
      {/if}
    <!-- Layer 2: Slide Text (exact 1920x1080 OpenLP coordinates) -->
    {:else if showText}
      {#key `${slide?.id}-${slide?.text}-${allCaps}`}
        <div class="main-box" style={mainBoxStyle} in:enter|global={{ how: transition, back }} out:leave|global={{ how: transition, back }}>
          {#if renderedSecondHtml != null}
            <div class="main-text dual" class:balanced={balanceLines}>
              <div>{@html renderedHtml}</div>
              <div>{@html renderedSecondHtml}</div>
            </div>
          {:else}
            <div class="main-text" class:balanced={balanceLines}>{@html renderedHtml}</div>
          {/if}
        </div>
      {/key}

      {#if showFooter}
        {#key footerText}
          <div class="footer-box" style={footerBoxStyle} in:fade|global={{ how: transition }} out:fade|global={{ how: transition }}>{footerText}</div>
        {/key}
      {/if}
      <!-- Items placed on this slide (they belong to its text: hidden with it) -->
      {#if slideItems?.items?.length}
        <ItemLayer items={slideItems.items} since={slideItems.since} offset={clockOffset} {scale} z={2} />
      {/if}
    {/if}

    <!-- Layer 3: Props -->
    {#if showProps && mask !== 'black'}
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
    {#if overlays?.length}
      {#each overlays as ov (ov.id)}
        <ItemLayer items={ov.items} since={ov.since_ms} offset={clockOffset} {scale} hideWhenDone={ov.hide_when_done} z={3} />
      {/each}
    {/if}

    <!-- Layer 4: Black / Desktop Mask -->
    <!-- A browser page can't reveal the OS desktop, so on the projector "desktop" hides
         everything (like black) while staying fullscreen; previews show a label for the operator. -->
    <div class="black-mask" class:active={mask === 'black' || (mask === 'desktop' && isOutput)} style={background ? `background: ${background};` : ''}></div>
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
    transition: opacity 200ms ease;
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
