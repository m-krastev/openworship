<script>
  import { onMount } from 'svelte';
  import { renderOpenLpTags } from '../lib/formatTags.js';

  let {
    slide = null,
    theme = null,
    media = null,
    propsLayer = null,
    mask = 'normal',
    allCaps = false,
    showBibleRefHeader = true,
    customFormatTags = [],
    animate = true,
    showProps = true
  } = $props();

  let wrapperEl = $state(null);
  let mainBoxEl = $state(null);
  let mainContentEl = $state(null);
  let scale = $state(1);
  let fitRatio = $state(1);
  let nowMs = $state(Date.now());

  onMount(() => {
    const updateScale = () => {
      if (!wrapperEl) return;
      const rect = wrapperEl.getBoundingClientRect();
      if (rect.width > 0 && rect.height > 0) {
        scale = Math.min(rect.width / 1920, rect.height / 1080);
      }
    };
    updateScale();
    const ro = new ResizeObserver(updateScale);
    if (wrapperEl) ro.observe(wrapperEl);
    const id = setInterval(() => {
      nowMs = Date.now();
    }, 250);
    return () => {
      ro.disconnect();
      clearInterval(id);
    };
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
  let renderedHtml = $derived(renderOpenLpTags(slide?.text || '', customFormatTags));

  // Auto-shrink font size ONLY when text overflows the theme's bounding box (prevents Bible/long verse clipping!)
  $effect(() => {
    const _deps = [renderedHtml, theme?.name, theme?.font_main_size, theme?.font_main_height, theme?.font_main_width, allCaps, showBibleRefHeader];
    fitRatio = 1;
    requestAnimationFrame(() => {
      if (!mainBoxEl || !mainContentEl) return;
      const boxH = mainBoxEl.clientHeight;
      const contentH = mainContentEl.scrollHeight;
      if (boxH > 0 && contentH > boxH) {
        const ratio = Math.max(0.35, Math.min(1, (boxH / contentH) * 0.94));
        fitRatio = ratio;
      }
    });
  });

  let bgKind = $derived.by(() => {
    if (theme) {
      if (theme.background_type === 'image' && theme.bg_url) return 'image';
      if (theme.background_type === 'video' && theme.bg_url) return 'video';
      if (theme.background_type === 'gradient') return 'gradient';
      return 'solid';
    }
    return media?.kind || 'gradient';
  });

  let bgValue = $derived.by(() => {
    if (theme) {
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
    const baseSizePt = theme ? theme.font_main_size : 54;
    const fontSizePt = Math.max(16, Math.round(baseSizePt * fitRatio * 10) / 10);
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
      allCaps ? 'text-transform: uppercase' : ''
    ]
      .filter(Boolean)
      .join('; ');
  });

  // Exact OpenLP footer visibility & box geometry:
  // If theme hides footer via font_footer_size === 0, height === 0, width === 0, or y >= 1080 -> DO NOT SHOW!
  let showFooter = $derived.by(() => {
    if (!slide?.footer) return false;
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
      textShadow ? `text-shadow: ${textShadow}` : ''
    ]
      .filter(Boolean)
      .join('; ');
  });

  let countdownText = $derived.by(() => {
    if (!showProps || !propsLayer?.countdown_target) return null;
    const target = Date.parse(propsLayer.countdown_target);
    if (Number.isNaN(target)) return null;
    const diff = Math.max(0, Math.floor((target - nowMs) / 1000));
    const m = Math.floor(diff / 60);
    const s = diff % 60;
    return `${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
  });
</script>

<div class="canvas-wrapper" bind:this={wrapperEl}>
  <div class="stage-1080p" style="transform: translate(-50%, -50%) scale({scale});">
    <!-- Layer 1: Background / Theme -->
    {#if bgKind === 'image'}
      <div
        class="bg-layer bg-image"
        style="background-image: url('{bgValue}');"
      ></div>
    {:else if bgKind === 'video'}
      <video
        class="bg-layer bg-video"
        src={bgValue}
        autoplay
        loop
        muted
        playsinline
      ></video>
    {:else}
      <div class="bg-layer" style="background: {bgValue};"></div>
    {/if}

    <!-- Optional Scrim (only when no OpenLP theme is active, or explicitly dialed up) -->
    {#if !theme && media?.scrim && mask !== 'black' && (media?.dim ?? 0) > 0}
      <div class="scrim-layer" style="background: rgba(0, 0, 0, {media.dim});"></div>
    {/if}

    <!-- Layer 2: Slide Text (exact 1920x1080 OpenLP coordinates) -->
    {#if showText}
      {#key `${slide?.id}-${slide?.text}-${allCaps}`}
        <div class="main-box" class:animated={animate} style={mainBoxStyle} bind:this={mainBoxEl}>
          <div class="main-inner" bind:this={mainContentEl}>
            {#if showBibleRefHeader && slide.verse_ref}
              <div class="verse-badge">{slide.verse_ref}</div>
            {/if}
            <div class="main-text">{@html renderedHtml}</div>
          </div>
        </div>
      {/key}

      {#if showFooter}
        <div class="footer-box" style={footerBoxStyle}>{slide.footer}</div>
      {/if}
    {/if}

    <!-- Layer 3: Props -->
    {#if showProps && mask !== 'black'}
      {#if propsLayer?.logo_visible}
        <div class="prop-logo">{propsLayer.logo_text || 'OpenWorship'}</div>
      {/if}
      {#if countdownText}
        <div class="prop-countdown">
          <div class="cd-label">{propsLayer.countdown_label || 'Начало след'}</div>
          <div class="cd-time">{countdownText}</div>
        </div>
      {/if}
      {#if propsLayer?.alert_text}
        <div class="prop-alert">{propsLayer.alert_text}</div>
      {/if}
    {/if}

    <!-- Layer 4: Black / Desktop Mask -->
    <div class="black-mask" class:active={mask === 'black'}></div>
    {#if mask === 'desktop'}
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

  .main-box.animated {
    animation: fadeIn 180ms ease-out;
  }

  @keyframes fadeIn {
    from {
      opacity: 0;
    }
    to {
      opacity: 1;
    }
  }

  .verse-badge {
    font-size: 36pt;
    font-weight: 700;
    color: #93c5fd;
    margin-bottom: 18px;
  }

  .main-text {
    width: 100%;
  }

  .footer-box {
    position: absolute;
    z-index: 2;
    overflow: hidden;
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

  .prop-alert {
    position: absolute;
    bottom: 48px;
    left: 50%;
    transform: translateX(-50%);
    z-index: 4;
    background: rgba(220, 38, 38, 0.94);
    color: #fff;
    padding: 18px 42px;
    border-radius: 14px;
    font-size: 32pt;
    font-weight: 700;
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
