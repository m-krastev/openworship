<script>
  // Show: the slides that change by themselves, out of the way until they are used. While they run
  // the button is lit and says how often.
  import { api } from '../../lib/api.js';
  import * as icons from '../../lib/icons.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Icon from '../Icon.svelte';
  import Menu from '../../lib/ui/Menu.svelte';
  import MenuItem from '../../lib/ui/MenuItem.svelte';
  import LoopDelay from './LoopDelay.svelte';

  const { t, server, serviceList } = useConsole();
  let open = $state(false);
  const loop = $derived(server.autoLoop);
  function play(once) {
    api.setAutoLoop(!(loop.enabled && !!loop.once === once), serviceList.loopInterval, once);
    open = false;
  }
</script>

<Menu bind:open align="end" label={t('loop_menu')}>
  {#snippet trigger(props)}
    <button type="button" class="loop-btn" class:on={loop.enabled} title={t('loop_menu')} aria-label={t('loop_menu')} {...props}>
      <Icon path={loop.enabled && loop.once ? icons.mdiRepeatOnce : icons.mdiRepeat} size={16} />
      {#if loop.enabled}<span>{loop.interval_secs}s</span>{/if}
    </button>
  {/snippet}
  <div class="ow-menu-label">{t('loop_menu')}</div>
  <MenuItem checked={loop.enabled && !loop.once} onclick={() => play(false)}>{t('auto_loop_hint')}</MenuItem>
  <MenuItem checked={loop.enabled && !!loop.once} onclick={() => play(true)}>{t('play_to_end_hint')}</MenuItem>
  <div class="ow-menu-sep"></div>
  <label class="loop-delay">{t('slide_delay')} <LoopDelay /></label>
</Menu>

<style>
  .loop-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    min-width: 38px;
    height: 34px;
    padding: 0 8px;
    background: transparent;
    border: 1px solid transparent;
    border-radius: var(--r-sm);
    font-size: var(--text-xs);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    color: var(--muted);
  }
  .loop-btn:hover {
    background: var(--bg);
    border-color: var(--border);
    color: var(--text-1);
  }
  .loop-btn.on {
    background: var(--accent-tint);
    border-color: var(--accent);
    color: var(--accent-hover);
  }
  .loop-delay {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 6px 10px;
    font-size: var(--text-sm);
  }
</style>
