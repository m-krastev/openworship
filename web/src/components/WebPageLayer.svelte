<script>
  // A web page on the 1920x1080 stage of SlideCanvas: the page itself on the projector, its name
  // and address everywhere else (a second and third copy of a page is too much for an old laptop).
  import { mdiWeb } from '@mdi/js';
  import { frameUrl } from '../lib/webPage.js';
  import Icon from './Icon.svelte';

  let { page, isOutput = false, scale = 1 } = $props();

  // Zoomed, the page believes the screen is smaller.
  const zoom = $derived((page.zoom ?? 100) / 100);

  /** Shown when it has loaded, or after this long: some pages never finish. */
  const LONG_ENOUGH = 8000;
  let loadedUrl = $state('');
  $effect(() => {
    const url = page.url;
    const timer = setTimeout(() => (loadedUrl = url), LONG_ENOUGH);
    return () => clearTimeout(timer);
  });
</script>

{#if isOutput}
  <!-- The page can run and look as on its own site, but not touch this one: it can't leave its
       frame, open windows or download, and nobody can click in it. Of our address it learns
       "http://127.0.0.1:4317" and no more; sites with players refuse to play without that. It is
       laid out for the projector's real pixels, not for the scaled stage. -->
  {#key page.url}
    <iframe
      class="web-page"
      class:loaded={loadedUrl === page.url}
      src={frameUrl(page.url)}
      title={page.title}
      sandbox="allow-scripts allow-same-origin"
      referrerpolicy="strict-origin"
      allow="camera 'none'; microphone 'none'; geolocation 'none'; display-capture 'none'; fullscreen 'none'"
      inert
      style="width: {(1920 * scale) / zoom}px; height: {(1080 * scale) / zoom}px; transform: scale({zoom / scale});"
      onload={() => (loadedUrl = page.url)}
    ></iframe>
  {/key}
{:else}
  <div class="web-stand-in">
    <Icon path={mdiWeb} size={200} />
    <strong>{page.title}</strong>
    <span>{page.url}</span>
  </div>
{/if}

<style>
  .web-page,
  .web-stand-in {
    position: absolute;
    left: 0;
    top: 0;
    z-index: 2;
  }
  .web-page {
    border: 0;
    background: #fff;
    transform-origin: 0 0;
    opacity: 0;
  }
  .web-page.loaded {
    opacity: 1;
  }
  .web-stand-in {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 40px;
    width: 1920px;
    height: 1080px;
    padding: 0 120px;
    background: #18181b;
    color: #ececee;
    font-family: system-ui, sans-serif;
    text-align: center;
  }
  .web-stand-in strong {
    max-width: 100%;
    font-size: 96px;
    line-height: 1.2;
    font-weight: 600;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    line-clamp: 3;
    -webkit-line-clamp: 3;
    overflow: hidden;
  }
  .web-stand-in span {
    max-width: 100%;
    font-size: 60px;
    color: #a1a1aa;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
