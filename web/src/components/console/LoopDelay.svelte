<script>
  // OpenLP's "Delay between slides".
  import { api } from '../../lib/api.js';
  import { useConsole } from '../../lib/console/console.svelte.js';

  const { t, server, serviceList } = useConsole();

  const LOOP_DELAYS = [1, 2, 3, 5, 8, 10, 15, 20, 30, 45, 60, 90, 120, 180];
</script>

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
  .loop-sel {
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--r-sm);
    font-size: var(--text-xs);
    padding: 2px 4px;
    color: var(--muted);
  }
</style>
