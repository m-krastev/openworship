<script>
  import { onMount } from 'svelte';
  import { snapshot } from '../lib/ws.js';
  import { computeDisplayFontVw } from '../lib/reflow.js';

  let nowMs = $state(Date.now());

  onMount(() => {
    const id = setInterval(() => {
      nowMs = Date.now();
    }, 250);
    return () => clearInterval(id);
  });

  let layers = $derived($snapshot?.layers);
  let media = $derived(layers?.media);
  let mask = $derived(layers?.mask || 'normal');
  let props = $derived(layers?.props);
  let item = $derived(layers?.slide?.item);
  let slideIdx = $derived(layers?.slide?.slide_index ?? 0);
  let slide = $derived(item?.slides?.[slideIdx] ?? null);
  let showText = $derived(mask === 'normal' && slide != null);
  let fontVw = $derived(computeDisplayFontVw(slide?.text || ''));
  let nextPreload = $derived($snapshot?.next_preload_media);

  let countdownText = $derived.by(() => {
    if (!props?.countdown_target) return null;
    const target = Date.parse(props.countdown_target);
    if (Number.isNaN(target)) return null;
    const diff = Math.max(0, Math.floor((target - nowMs) / 1000));
    const m = Math.floor(diff / 60);
    const s = diff % 60;
    return `${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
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
<div class="display-root" ondblclick={toggleFullscreen}>
  <!-- Layer 1: Media / Background -->
  {#if media?.kind === 'image'}
    <div
      class="bg-layer bg-image"
      style="background-image: url('{media.value}'); filter: blur({media.blur || 0}px);"
    ></div>
  {:else if media?.kind === 'video'}
    <video
      class="bg-layer bg-video"
      src={media.value}
      autoplay
      loop
      muted
      playsinline
      style="filter: blur({media.blur || 0}px);"
    ></video>
  {:else}
    <div
      class="bg-layer"
      style="background: {media?.value || '#080c16'};"
    ></div>
  {/if}

  <!-- Automatic Readability Scrim -->
  {#if media?.scrim && mask !== 'black'}
    <div
      class="scrim-layer"
      style="background: rgba(0, 0, 0, {media?.dim ?? 0.25});"
    ></div>
  {/if}

  <!-- Layer 2: Slide Text -->
  {#if showText}
    <div class="slide-layer">
      {#key `${item?.id}-${slideIdx}-${slide?.text}`}
        <div class="slide-content">
          {#if slide.verse_ref}
            <div class="verse-badge">{slide.verse_ref}</div>
          {/if}
          <div class="slide-text" style="font-size: {fontVw}vw;">
            {slide.text}
          </div>
        </div>
      {/key}
      {#if slide.footer}
        <div class="slide-footer">{slide.footer}</div>
      {/if}
    </div>
  {/if}

  <!-- Layer 3: Props / Overlays -->
  {#if mask !== 'black'}
    {#if props?.logo_visible}
      <div class="prop-logo">{props.logo_text || 'OpenWorship'}</div>
    {/if}

    {#if countdownText}
      <div class="prop-countdown">
        <div class="cd-label">{props.countdown_label || 'Начало след'}</div>
        <div class="cd-time">{countdownText}</div>
      </div>
    {/if}

    {#if props?.alert_text}
      <div class="prop-alert">{props.alert_text}</div>
    {/if}
  {/if}

  <!-- Layer 4: Black Mask -->
  <div class="black-mask" class:active={mask === 'black'}></div>

  <!-- Invisible Preloader for next service item's media -->
  {#if nextPreload}
    <img class="preload" src={nextPreload} alt="" />
  {/if}
</div>

<style>
  .display-root {
    position: relative;
    width: 100vw;
    height: 100vh;
    overflow: hidden;
    background: #000;
    user-select: none;
    cursor: none;
  }

  .bg-layer,
  .scrim-layer,
  .black-mask {
    position: absolute;
    inset: 0;
    transition: opacity 280ms ease;
  }

  .bg-image {
    background-size: cover;
    background-position: center;
    transform: scale(1.03);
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
    justify-content: center;
    padding: 6vh 7vw 9vh;
    z-index: 2;
  }

  .slide-content {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2vh;
    max-width: 92vw;
    animation: fadeIn 200ms ease-out;
  }

  @keyframes fadeIn {
    from {
      opacity: 0;
      transform: translateY(6px);
    }
    to {
      opacity: 1;
      transform: translateY(0);
    }
  }

  .verse-badge {
    font-size: 2.1vw;
    font-weight: 700;
    letter-spacing: 0.03em;
    color: #93c5fd;
    text-shadow: 0 2px 14px rgba(0, 0, 0, 0.85);
  }

  .slide-text {
    white-space: pre-wrap;
    text-align: center;
    font-weight: 700;
    line-height: 1.32;
    color: #ffffff;
    text-shadow:
      0 3px 16px rgba(0, 0, 0, 0.9),
      0 1px 4px rgba(0, 0, 0, 0.95);
    word-break: break-word;
  }

  .slide-footer {
    position: absolute;
    bottom: 2.4vh;
    left: 4vw;
    right: 4vw;
    text-align: center;
    font-size: 1.35vw;
    color: rgba(255, 255, 255, 0.72);
    text-shadow: 0 1px 6px rgba(0, 0, 0, 0.9);
  }

  .prop-logo {
    position: absolute;
    top: 3vh;
    right: 3.5vw;
    z-index: 3;
    font-size: 1.8vw;
    font-weight: 800;
    letter-spacing: 0.06em;
    color: rgba(255, 255, 255, 0.75);
    text-shadow: 0 2px 10px rgba(0, 0, 0, 0.8);
  }

  .prop-countdown {
    position: absolute;
    inset: 0;
    z-index: 3;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 1.5vh;
    pointer-events: none;
  }

  .cd-label {
    font-size: 2.6vw;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.85);
    text-transform: uppercase;
    letter-spacing: 0.14em;
    text-shadow: 0 2px 12px rgba(0, 0, 0, 0.8);
  }

  .cd-time {
    font-size: 11vw;
    font-weight: 800;
    font-variant-numeric: tabular-nums;
    color: #ffffff;
    text-shadow: 0 6px 32px rgba(0, 0, 0, 0.9);
  }

  .prop-alert {
    position: absolute;
    bottom: 4vh;
    left: 50%;
    transform: translateX(-50%);
    z-index: 4;
    background: rgba(220, 38, 38, 0.92);
    color: #fff;
    padding: 1.4vh 3vw;
    border-radius: 12px;
    font-size: 2.1vw;
    font-weight: 700;
    box-shadow: 0 10px 30px rgba(0, 0, 0, 0.5);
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

  .preload {
    position: absolute;
    width: 1px;
    height: 1px;
    opacity: 0;
    pointer-events: none;
  }
</style>
