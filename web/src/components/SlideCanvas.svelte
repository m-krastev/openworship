<script>
  import { onMount } from 'svelte';
  import { computeDisplayFontVw } from '../lib/reflow.js';

  let {
    slide = null,
    theme = null,
    media = null,
    propsLayer = null,
    mask = 'normal',
    animate = true,
    showProps = true
  } = $props();

  let nowMs = $state(Date.now());

  onMount(() => {
    const id = setInterval(() => {
      nowMs = Date.now();
    }, 250);
    return () => clearInterval(id);
  });

  let showText = $derived(mask === 'normal' && slide != null);
  let fontCqw = $derived(computeDisplayFontVw(slide?.text || ''));

  // Resolve background from OpenLP theme first, falling back to MediaLayer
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

  let textAlign = $derived.by(() => {
    if (!theme) return 'center';
    if (theme.horizontal_align === 0) return 'left';
    if (theme.horizontal_align === 1) return 'right';
    if (theme.horizontal_align === 3) return 'justify';
    return 'center';
  });

  let verticalJustify = $derived.by(() => {
    if (!theme) return 'center';
    if (theme.vertical_align === 0) return 'flex-start';
    if (theme.vertical_align === 2) return 'flex-end';
    return 'center';
  });

  let textStyle = $derived.by(() => {
    const parts = [
      `font-size: ${fontCqw}cqw`,
      `text-align: ${textAlign}`
    ];
    if (theme) {
      parts.push(`font-family: "${theme.font_main_name}", Arial, sans-serif`);
      parts.push(`color: ${theme.font_main_color || '#FFFFFF'}`);
      parts.push(`font-weight: ${theme.font_main_bold ? 700 : 400}`);
      parts.push(`font-style: ${theme.font_main_italics ? 'italic' : 'normal'}`);
      const shadows = [];
      if (theme.font_main_outline) {
        const oc = theme.font_main_outline_color || '#000000';
        const os = Math.max(1, theme.font_main_outline_size || 1);
        shadows.push(
          `-${os}px -${os}px 0 ${oc}`,
          `${os}px -${os}px 0 ${oc}`,
          `-${os}px ${os}px 0 ${oc}`,
          `${os}px ${os}px 0 ${oc}`
        );
      }
      if (theme.font_main_shadow) {
        const sc = theme.font_main_shadow_color || '#000000';
        const ss = Math.max(2, theme.font_main_shadow_size || 3);
        shadows.push(`${ss}px ${ss}px ${ss * 2}px ${sc}`);
      }
      if (shadows.length > 0) {
        parts.push(`text-shadow: ${shadows.join(', ')}`);
      }
    }
    return parts.join('; ');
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

<div class="canvas-root">
  <!-- Layer 1: Background / Theme -->
  {#if bgKind === 'image'}
    <div
      class="bg-layer bg-image"
      style="background-image: url('{bgValue}'); filter: blur({media?.blur || 0}px);"
    ></div>
  {:else if bgKind === 'video'}
    <video
      class="bg-layer bg-video"
      src={bgValue}
      autoplay
      loop
      muted
      playsinline
      style="filter: blur({media?.blur || 0}px);"
    ></video>
  {:else}
    <div class="bg-layer" style="background: {bgValue};"></div>
  {/if}

  <!-- Automatic Readability Scrim -->
  {#if media?.scrim && mask !== 'black' && (media?.dim ?? 0) > 0}
    <div class="scrim-layer" style="background: rgba(0, 0, 0, {media.dim});"></div>
  {/if}

  <!-- Layer 2: Slide Text -->
  {#if showText}
    <div class="slide-layer" style="justify-content: {verticalJustify};">
      {#key `${slide?.id}-${slide?.text}`}
        <div class="slide-content" class:animated={animate}>
          {#if slide.verse_ref}
            <div class="verse-badge">{slide.verse_ref}</div>
          {/if}
          <div class="slide-text" style={textStyle}>
            {slide.text}
          </div>
        </div>
      {/key}
      {#if slide.footer}
        <div
          class="slide-footer"
          style={theme ? `color: ${theme.font_footer_color}; font-family: "${theme.font_footer_name}", Arial, sans-serif;` : ''}
        >
          {slide.footer}
        </div>
      {/if}
    </div>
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

  <!-- Layer 4: Black Mask -->
  <div class="black-mask" class:active={mask === 'black'}></div>
</div>

<style>
  .canvas-root {
    position: relative;
    width: 100%;
    height: 100%;
    overflow: hidden;
    background: #000;
    container-type: inline-size;
    user-select: none;
  }

  .bg-layer,
  .scrim-layer,
  .black-mask {
    position: absolute;
    inset: 0;
    transition: opacity 220ms ease;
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

  .slide-layer {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    padding: 6% 7% 9%;
    z-index: 2;
  }

  .slide-content {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2cqw;
    max-width: 92%;
  }

  .slide-content.animated {
    animation: fadeIn 180ms ease-out;
  }

  @keyframes fadeIn {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
    to {
      opacity: 1;
      transform: translateY(0);
    }
  }

  .verse-badge {
    font-size: 2.1cqw;
    font-weight: 700;
    letter-spacing: 0.03em;
    color: #93c5fd;
    text-shadow: 0 2px 10px rgba(0, 0, 0, 0.85);
  }

  .slide-text {
    white-space: pre-wrap;
    font-weight: 700;
    line-height: 1.3;
    color: #ffffff;
    text-shadow:
      0 2px 12px rgba(0, 0, 0, 0.9),
      0 1px 3px rgba(0, 0, 0, 0.95);
    word-break: break-word;
  }

  .slide-footer {
    position: absolute;
    bottom: 2.5%;
    left: 4%;
    right: 4%;
    text-align: center;
    font-size: 1.35cqw;
    color: rgba(255, 255, 255, 0.78);
    text-shadow: 0 1px 5px rgba(0, 0, 0, 0.9);
  }

  .prop-logo {
    position: absolute;
    top: 3.5%;
    right: 3.5%;
    z-index: 3;
    font-size: 1.8cqw;
    font-weight: 800;
    color: rgba(255, 255, 255, 0.8);
    text-shadow: 0 2px 8px rgba(0, 0, 0, 0.8);
  }

  .prop-countdown {
    position: absolute;
    inset: 0;
    z-index: 3;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 1.5cqw;
    pointer-events: none;
  }

  .cd-label {
    font-size: 2.6cqw;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.88);
    text-transform: uppercase;
    letter-spacing: 0.14em;
    text-shadow: 0 2px 10px rgba(0, 0, 0, 0.85);
  }

  .cd-time {
    font-size: 11cqw;
    font-weight: 800;
    font-variant-numeric: tabular-nums;
    color: #ffffff;
    text-shadow: 0 4px 24px rgba(0, 0, 0, 0.9);
  }

  .prop-alert {
    position: absolute;
    bottom: 4%;
    left: 50%;
    transform: translateX(-50%);
    z-index: 4;
    background: rgba(220, 38, 38, 0.92);
    color: #fff;
    padding: 1.2cqw 2.6cqw;
    border-radius: 1cqw;
    font-size: 2.1cqw;
    font-weight: 700;
  }

  .black-mask {
    background: #000;
    opacity: 0;
    pointer-events: none;
    z-index: 10;
  }
  .black-mask.active {
    opacity: 1;
  }
</style>
