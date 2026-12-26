<script>
  // The live web page as it is on the projector: a click in it is a click on the page, the wheel
  // scrolls it. (No focus and no keys: those stay the console's.)
  import { onMount } from 'svelte';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import { pointOnPicture } from '../../lib/webPage.js';

  const { t, webPages } = useConsole();
  let src = $state('');

  onMount(() => {
    const over = new AbortController();
    const wait = (ms) => new Promise((r) => setTimeout(r, ms));
    (async () => {
      let after = 0;
      while (!over.signal.aborted) {
        // The server takes pictures only while somebody asks for them.
        if (document.hidden) {
          await new Promise((r) => document.addEventListener('visibilitychange', r, { once: true }));
          continue;
        }
        try {
          const res = await fetch(`/api/web/picture?after=${after}`, { signal: over.signal });
          if (res.status !== 200) {
            await wait(500);
            continue;
          }
          const picture = await res.blob();
          if (over.signal.aborted) break;
          after = Number(res.headers.get('x-ow-picture'));
          URL.revokeObjectURL(src);
          src = URL.createObjectURL(picture);
        } catch {
          await wait(1500);
        }
      }
    })();
    return () => {
      over.abort();
      URL.revokeObjectURL(src);
    };
  });

  function onclick(e) {
    const at = pointOnPicture(e.currentTarget, e);
    if (at) webPages.act({ do: 'click', ...at });
  }

  // A wheel turns in many small steps: they go together.
  let turned = 0;
  let sending = null;
  function onwheel(e) {
    // (A pinch on a touchpad.)
    if (e.ctrlKey) return;
    const at = pointOnPicture(e.currentTarget, e);
    if (!at) return;
    e.preventDefault();
    turned += e.deltaY * (e.deltaMode === 1 ? 33 : e.deltaMode === 2 ? 500 : 1);
    sending ??= setTimeout(() => {
      const dy = Math.max(-5000, Math.min(5000, turned));
      [turned, sending] = [0, null];
      if (dy) webPages.act({ do: 'wheel', ...at, dy });
    }, 120);
  }
</script>

{#if src}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
  <img class="web-picture" {src} alt={t('web_picture')} title={t('web_picture')} draggable="false" onmousedown={(e) => e.preventDefault()} {onclick} {onwheel} />
{/if}

<style>
  .web-picture {
    position: absolute;
    inset: 0;
    z-index: 3;
    width: 100%;
    height: 100%;
    object-fit: contain;
    background: #000;
    cursor: pointer;
  }
</style>
