<script>
  // OpenLP's "Play Slides in Loop" / "Play Slides to End" and "Delay between slides".
  import { api } from '../../lib/api.js';
  import * as icons from '../../lib/icons.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Icon from '../Icon.svelte';

  const { t, server, serviceList } = useConsole();

  const LOOP_DELAYS = [1, 2, 3, 5, 8, 10, 15, 20, 30, 45, 60, 90, 120, 180];
</script>

<!-- OpenLP's "Play Slides in Loop" / "Play Slides to End" and "Delay between slides" -->
<button
  class="icon-btn"
  class:active-ico={server.autoLoop.enabled && !server.autoLoop.once}
  title={t('auto_loop_hint')}
  onclick={() => api.setAutoLoop(!(server.autoLoop.enabled && !server.autoLoop.once), serviceList.loopInterval, false)}
>
  <Icon path={icons.mdiRepeat} size={16} />
</button>
<button
  class="icon-btn"
  class:active-ico={server.autoLoop.enabled && server.autoLoop.once}
  title={t('play_to_end_hint')}
  onclick={() => api.setAutoLoop(!(server.autoLoop.enabled && server.autoLoop.once), serviceList.loopInterval, true)}
>
  <Icon path={icons.mdiRepeatOnce} size={16} />
</button>
<select
  class="loop-sel"
  title={t('slide_delay')}
  value={server.autoLoop.enabled ? server.autoLoop.interval_secs : serviceList.loopInterval}
  onchange={(e) => {
    serviceList.loopInterval = Number(e.target.value);
    if (server.autoLoop.enabled) api.setAutoLoop(true, serviceList.loopInterval, server.autoLoop.once);
  }}
>
  {#each LOOP_DELAYS.includes(server.autoLoop.interval_secs) ? LOOP_DELAYS : [...LOOP_DELAYS, server.autoLoop.interval_secs].sort((a, b) => a - b) as s}
    <option value={s}>{s}s</option>
  {/each}
</select>

<style>
  @import './console.css';

  .loop-sel {
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--r-sm);
    font-size: var(--text-xs);
    padding: 2px 4px;
    color: var(--muted);
  }
</style>
