<script>
  import { onMount } from 'svelte';
  import { snapshot } from '../lib/ws.js';
  import { formatLowerThirdLines } from '../lib/reflow.js';
  import { stripOpenLpTags } from '../lib/formatTags.js';

  onMount(() => {
    // Ensure OBS Browser Source gets true alpha transparency
    document.documentElement.style.background = 'transparent';
    document.body.style.background = 'transparent';
  });

  let layers = $derived($snapshot?.layers);
  let mask = $derived(layers?.mask || 'normal');
  let item = $derived(layers?.slide?.item);
  let slideIdx = $derived(layers?.slide?.slide_index ?? 0);
  let slide = $derived(item?.slides?.[slideIdx] ?? null);
  let visible = $derived(mask === 'normal' && slide != null);
  let allCaps = $derived($snapshot?.all_caps ?? false);
  let lines = $derived(formatLowerThirdLines(stripOpenLpTags(slide?.text || '')));
</script>

<div class="obs-root">
  {#if visible && lines.length > 0}
    {#key `${item?.id}-${slideIdx}-${slide?.text}`}
      <div class="lower-third">
        {#if slide.verse_ref}
          <div class="lt-ref">{slide.verse_ref}</div>
        {/if}
        {#each lines as line}
          <div class="lt-line" style={allCaps ? 'text-transform: uppercase;' : ''}>{line}</div>
        {/each}
      </div>
    {/key}
  {/if}
</div>

<style>
  .obs-root {
    width: 100vw;
    height: 100vh;
    display: flex;
    align-items: flex-end;
    justify-content: center;
    padding: 0 5vw 4.5vh;
    background: transparent;
    overflow: hidden;
  }

  .lower-third {
    background: rgba(10, 14, 24, 0.84);
    border: 1px solid rgba(255, 255, 255, 0.16);
    border-left: 5px solid #3b82f6;
    backdrop-filter: blur(8px);
    padding: 1.6vh 2.6vw;
    border-radius: 12px;
    max-width: 88vw;
    text-align: center;
    box-shadow: 0 12px 36px rgba(0, 0, 0, 0.55);
    animation: rise 180ms ease-out;
  }

  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(10px);
    }
    to {
      opacity: 1;
      transform: translateY(0);
    }
  }

  .lt-ref {
    font-size: 1.55vw;
    font-weight: 700;
    color: #93c5fd;
    margin-bottom: 0.4vh;
    letter-spacing: 0.03em;
  }

  .lt-line {
    font-size: 2.35vw;
    font-weight: 700;
    line-height: 1.28;
    color: #ffffff;
    text-shadow: 0 2px 8px rgba(0, 0, 0, 0.85);
  }
</style>
