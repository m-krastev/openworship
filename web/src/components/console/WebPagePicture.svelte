<script>
  // A web page as it is on the projector (`of`: 'live') or in Preview ('preview'): a click in it is
  // a click on that page, the wheel scrolls it. (No focus and no keys: those stay the console's.)
  import { onMount } from 'svelte';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import { pointOnPicture } from '../../lib/webPage.js';

  /** `rests`: the same page is on the projector. This one is asked for only while it is used, so that
      its browser can end: a small computer has three others open then. */
  let { of, item, rests = false } = $props();
  const { t, server, webPages } = useConsole();
  const REST_AFTER = 30_000;
  /** Its browser starts anew after a rest: on an old computer that takes a while. */
  const START_MOST = 120_000;
  let src = $state('');
  /** No new picture comes, so what is here may be long gone: nothing to click on. */
  let failing = $state(false);
  let resting = $state(false);
  $effect(() => {
    if (of !== 'preview') return;
    webPages.resting = resting;
    return () => (webPages.resting = false);
  });
  let used = Date.now();
  let starting = false;
  let wake = null;
  function use() {
    used = Date.now();
    resting = false;
    wake?.();
  }
  const old = $derived(!resting && (failing || !server.webPages[of]?.controls));
  /** Where the last click was, until the picture shows what it did. */
  let mark = $state(null);

  // It went live just now, or its "Resume" was pressed: as if it was used.
  $effect(() => {
    void [rests, webPages.stirred];
    use();
  });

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
        if (rests && src && Date.now() - used > (starting ? START_MOST : REST_AFTER)) {
          resting = starting = true;
          await new Promise((r) => (wake = r));
          continue;
        }
        try {
          // (It answers within 20 s, also when nothing has changed.)
          const signal = AbortSignal.any([over.signal, AbortSignal.timeout(25_000)]);
          const res = await fetch(`/api/web/picture?of=${of}&item=${encodeURIComponent(item)}&after=${after}`, { signal });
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
          failing = false;
          mark = null;
          if (starting) [starting, used] = [false, Date.now()];
        } catch {
          if (over.signal.aborted) break;
          [after, failing] = [0, true];
          await wait(1000);
        }
      }
    })();
    return () => {
      over.abort();
      wake?.();
      clearInterval(looking);
      clearTimeout(marked);
      URL.revokeObjectURL(src);
    };
  });

  // Under the pointer it is never older than a moment.
  let looking;
  const look = () => {
    use();
    if (!document.hidden) webPages.act(of, { do: 'look' });
  };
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
    webPages.act(of, { do: 'click', ...at });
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
      if (dy) webPages.act(of, { do: 'wheel', ...at, dy });
    }, 120);
  }
</script>

{#if src}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
  <img class={['web-picture', of, { old }]} {src} alt={t('web_picture')} title={t(old ? 'web_picture_old' : 'web_picture')} draggable="false" onmousedown={(e) => e.preventDefault()} {onclick} {onwheel} {onpointerenter} {onpointerleave} />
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
  /* At a glance: which one is on the projector. */
  .web-picture.live {
    outline: 2px solid var(--live);
    outline-offset: -2px;
  }
  .web-picture.preview {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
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
    padding: 0 var(--sp-2);
    text-align: center;
    font-size: var(--text-md);
    color: var(--warn-text);
  }
  .web-mark {
    width: 24px;
    height: 24px;
    margin: calc(-1 * var(--sp-3)) 0 0 calc(-1 * var(--sp-3));
    border: 3px solid var(--accent);
    outline: 1px solid #fff;
    border-radius: 50%;
  }
</style>
