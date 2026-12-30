<script>
  // Under the picture of a web page, live or in Preview (`of`): scrolling, going back and zooming.
  // Live in the slides none of that is possible (the page is locked in there), so there the way to
  // its own window.
  import * as icons from '../../lib/icons.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import { ZOOMS } from '../../lib/webPage.js';
  import Button from '../../lib/ui/Button.svelte';
  import Icon from '../Icon.svelte';

  let { of } = $props();
  const id = $props.id();
  const { t, server, webPages } = useConsole();
  const live = $derived(of === 'live');
  const page = $derived((live ? server.live : server.preview)?.item?.web);
  const now = $derived(server.webPages[of]);
  const controls = $derived(now?.controls);
  const zoom = $derived(controls?.zoom ?? page?.zoom ?? 100);
</script>

{#snippet tool(act, icon, label, disabled = false)}
  <button type="button" class="icon-btn web-{act}" title={t(label)} aria-label={t(label)} disabled={!controls || disabled} onclick={() => webPages.act(of, { do: act })}><Icon path={icon} size={16} /></button>
{/snippet}

{#if now?.unreachable}
  <div class="web-controls web-unreachable" role="status">{t('web_unreachable')}</div>
{:else if live ? page?.window : now && now.state !== 'failed'}
  <!-- (Also before it can be controlled and while it is closed, so that nothing here moves.) -->
  <div class="web-controls" role="group" aria-labelledby={id}>
    <!-- (Not the arrows of the slides, which are near.) -->
    <div class="web-caption" {id}><span class={live ? 'live-dot' : 'preview-dot'}></span>{t(live || controls || webPages.resting ? `web_scroll_${of}` : 'web_checking')}</div>
    {#if !live && webPages.resting}
      <Button size="sm" class="web-resume" icon={icons.mdiPlay} onclick={webPages.stir}>{t('web_resume')}</Button>
    {:else}
    <div class="web-words">
      {#each [['up', icons.mdiArrowUp], ['down', icons.mdiArrowDown], ['back', icons.mdiArrowLeft]] as [act, icon] (act)}
        <Button size="sm" class="web-{act}" {icon} disabled={!controls} title={t(`web_${act}_hint`)} onclick={() => webPages.act(of, { do: act })}>{t(`web_${act}`)}</Button>
      {/each}
    </div>
    {/if}
    <div class="web-tools">
      {@render tool('top', icons.mdiArrowCollapseUp, 'web_top')}
      {@render tool('reload', icons.mdiRefresh, 'web_reload')}
      {@render tool('home', icons.mdiHomeOutline, 'web_home')}
      <span class="web-zoom">
        {@render tool('zoom_out', icons.mdiMagnifyMinusOutline, 'web_zoom_out', zoom <= ZOOMS[0])}
        <span class="web-percent">{zoom}%</span>
        {@render tool('zoom_in', icons.mdiMagnifyPlusOutline, 'web_zoom_in', zoom >= ZOOMS.at(-1))}
      </span>
    </div>
  </div>
{:else if live && page && now?.state === 'shown'}
  <div class="web-controls web-locked">
    <span>{t('web_locked')}</span>
    <Button size="sm" onclick={webPages.liveInWindow}>{t('web_in_window')}</Button>
  </div>
{/if}

<style>
  @import './console.css';

  .web-controls {
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding: 0 var(--sp-2) var(--sp-2);
    background: var(--bg);
    font-size: var(--text-md);
  }
  /* (Under the Black row.) */
  :global(.show-side) .web-controls {
    padding-top: var(--sp-1);
  }
  .web-caption {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-xs);
    font-weight: 600;
    color: var(--text-2);
  }
  .preview-dot {
    width: 8px;
    height: 8px;
    flex-shrink: 0;
    border-radius: 50%;
    background: var(--accent);
  }
  .web-words {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: var(--sp-2);
  }
  .web-words :global(.ow-btn) {
    padding: 0 var(--sp-2);
  }
  .web-tools,
  .web-zoom {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
  }
  .web-zoom {
    margin-left: auto;
  }
  .web-percent {
    min-width: 40px;
    text-align: center;
    color: var(--text-2);
    font-variant-numeric: tabular-nums;
  }
  .web-unreachable {
    color: var(--text-2);
  }
  .web-locked {
    align-items: flex-start;
    color: var(--text-2);
  }
</style>
