<script>
  // The live web page as it is on the projector: a click in it is a click on the page, the wheel
  // scrolls it. (No focus and no keys: those stay the console's.)
  import { onMount } from 'svelte';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import { pointOnPicture } from '../../lib/webPage.js';

  const { t, webPages } = useConsole();
  let src = $state('');
  /** No new picture comes, so what is here may be long gone: nothing to click on. */
  let old = $state(false);
  /** Where the last click was, until the picture shows what it did. */
  let mark = $state(null);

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
          // (It answers within 20 s, also when nothing has changed.)
          const signal = AbortSignal.any([over.signal, AbortSignal.timeout(25_000)]);
          const res = await fetch(`/api/web/picture?after=${after}`, { signal });
          if (res.status === 204) {
            await wait(500);
            continue;
          }
          if (res.status !== 200) throw new Error(`HTTP ${res.status}`);
          const picture = await res.blob();
          if (over.signal.aborted) break;
          after = Number(res.headers.get('x-ow-picture'));
          URL.revokeObjectURL(src);
          src = URL.createObjectURL(picture);
          old = false;
          mark = null;
        } catch {
          if (over.signal.aborted) break;
          [after, old] = [0, true];
          await wait(1000);
        }
      }
    })();
    return () => {
      over.abort();
      clearInterval(looking);
      clearTimeout(marked);
      URL.revokeObjectURL(src);
    };
  });

  // Under the pointer it is never older than a moment.
  let looking;
  const look = () => !document.hidden && webPages.act({ do: 'look' });
  function onpointerenter() {
    clearInterval(looking);
    looking = setInterval(look, 2000);
    look();
  }
  const onpointerleave = () => clearInterval(looking);

  let marked;
  function onclick(e) {
    const at = !old && pointOnPicture(e.currentTarget, e);
    if (!at) return;
    webPages.act({ do: 'click', ...at });
    const box = e.currentTarget.getBoundingClientRect();
    mark = { left: e.clientX - box.left, top: e.clientY - box.top };
    clearTimeout(marked);
    marked = setTimeout(() => (mark = null), 2000);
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
    if (old) return;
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
  <img class={['web-picture', { old }]} {src} alt={t('web_picture')} title={t(old ? 'web_picture_old' : 'web_picture')} draggable="false" onmousedown={(e) => e.preventDefault()} {onclick} {onwheel} {onpointerenter} {onpointerleave} />
  {#if mark}<span class="web-mark" style="left: {mark.left}px; top: {mark.top}px;"></span>{/if}
  {#if old}<span class="web-old" role="status">{t('web_picture_old')}</span>{/if}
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
  .web-picture.old {
    filter: brightness(0.35);
    cursor: default;
  }
  .web-old,
  .web-mark {
    position: absolute;
    z-index: 4;
    pointer-events: none;
  }
  .web-old {
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 0 8px;
    text-align: center;
    font-size: var(--text-sm);
    color: #fde68a;
  }
  .web-mark {
    width: 22px;
    height: 22px;
    margin: -11px 0 0 -11px;
    border: 3px solid var(--accent);
    outline: 1px solid #fff;
    border-radius: 50%;
  }
</style>
