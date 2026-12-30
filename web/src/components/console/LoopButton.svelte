<script>
  // OpenLP's "Play Slides in Loop": the slides change by themselves. How often is asked only while
  // they do. What a service item brings ("Auto play slides") lights the button too, and a press stops it.
  import { api } from '../../lib/api.js';
  import * as icons from '../../lib/icons.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Icon from '../Icon.svelte';

  /** `secondsAfter`: the button is at the left of a toolbar, and stays where it is when pressed. */
  let { size = 16, secondsAfter = false } = $props();
  const { t, server } = useConsole();
  const loop = $derived(server.autoLoop);
  const SECONDS = [1, 2, 3, 5, 8, 10, 15, 20, 30, 45, 60, 90, 120, 180];
  const choices = $derived([...new Set([...SECONDS, loop.interval_secs])].sort((a, b) => a - b));

  function onchange(e) {
    api.setAutoLoop(true, Number(e.currentTarget.value), loop.once);
    // The keys are Live's again: a clicker's would change the seconds.
    e.currentTarget.blur();
  }

  // Opened with the mouse and closed again without a choice, the browser leaves the keys with it. The
  // next one is Live's (while the list is open it takes the keys itself, and they don't come here).
  let byMouse = false;
  function onkeydown(e) {
    if (!byMouse) return;
    e.currentTarget.blur();
    if (e.key === 'Escape') e.stopPropagation();
  }
</script>

<span class="loop" class:on={loop.enabled} class:after={secondsAfter}>
  {#if loop.enabled}
    <select class="loop-sel" title={t('slide_delay')} aria-label={t('slide_delay')} value={loop.interval_secs} {onchange} {onkeydown} onpointerdown={() => (byMouse = true)} onblur={() => (byMouse = false)}>
      {#each choices as s (s)}<option value={s}>{t('loop_secs').replace('{n}', s)}</option>{/each}
    </select>
  {/if}
  <button type="button" class="loop-btn" title={t('auto_loop_hint')} aria-label={t('auto_loop_hint')} aria-pressed={loop.enabled} onclick={() => api.setAutoLoop(!loop.enabled, loop.interval_secs, false)}>
    <Icon path={icons.mdiRepeat} {size} />
  </button>
</span>

<style>
  .loop {
    display: inline-flex;
    align-items: center;
    border: 1px solid transparent;
    border-radius: var(--r-sm);
  }
  .loop.on {
    background: var(--accent-tint);
    border-color: var(--accent);
  }
  .loop-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 32px;
    min-height: 32px;
    padding: 0;
    background: transparent;
    border: 0;
    border-radius: var(--r-sm);
    color: var(--text-2);
  }
  .loop:not(.on) .loop-btn:hover {
    background: var(--hover);
    color: var(--text-1);
  }
  .loop.on .loop-btn {
    color: var(--accent-hover);
  }
  select {
    height: 24px;
    padding: 0 0 0 var(--sp-1);
    background: transparent;
    border: 0;
    border-right: 1px solid var(--accent);
    font-size: var(--text-xs);
    font-weight: 600;
    color: var(--accent-hover);
  }
  /* Only as wide as the seconds chosen, without the arrow. */
  :global(.deck-toolbar.tight) select {
    appearance: none;
    field-sizing: content;
    padding: 0 var(--sp-1);
  }
  .after select {
    order: 1;
    border-right: 0;
    border-left: 1px solid var(--accent);
  }
  option {
    background: var(--bg);
    color: var(--text-1);
  }
</style>
