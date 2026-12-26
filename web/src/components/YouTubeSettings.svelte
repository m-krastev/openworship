<script>
  // Settings > Integrations: yt-dlp, which downloads videos from YouTube for the Media tab. It is
  // got only with the button here, and only on the computer running OpenWorship.
  import { api } from '../lib/api.js';
  import { isLocalConsole } from '../lib/screens.js';
  import { useConsole } from '../lib/console/console.svelte.js';
  import Button from '../lib/ui/Button.svelte';
  import YouTubeProgress from './console/YouTubeProgress.svelte';

  const { t, youtube } = useConsole();
  let program = $state(null); // { found: { path, version, old, runtime } | null, megabytes }

  // When the dialog opens, and again when something has ended.
  $effect(() => {
    if (!isLocalConsole || youtube.running) return;
    api.youtubeProgram().then((p) => (program = p)).catch(() => {});
  });
  youtube.look();

  const found = $derived(program?.found);
</script>

<h4 class="ow-sec">YouTube</h4>
<div class="ow-card" data-youtube>
  <div class="ow-row">
    <div class="ow-row-text">
      <span class="ow-row-title" title={found?.path}>{program && !found ? t('yt_program_none') : `yt-dlp ${found?.version ?? ''}`}</span>
      {#if found?.old}<span class="ow-row-hint warn">{t(found.version ? 'yt_program_old' : 'yt_err_cannot_run')}</span>{/if}
      {#if found && !found.runtime}<span class="ow-row-hint warn">{t('yt_runtime_none')}</span>{/if}
      <span class="ow-row-hint">{t(!isLocalConsole ? 'yt_local_only' : program && !program.megabytes ? 'yt_by_hand' : 'yt_program_hint')}</span>
    </div>
    {#if program?.megabytes && !youtube.running}
      <Button variant={found && !found.old && found.runtime ? 'secondary' : 'primary'} size="sm" disabled={youtube.asking} onclick={youtube.getProgram}>
        {t(found ? 'yt_update' : 'yt_get').replace('{n}', program.megabytes)}
      </Button>
    {/if}
  </div>
  <div class="yt-state"><YouTubeProgress inSettings /></div>
</div>

<style>
  .warn {
    color: #fbbf24;
  }
  .yt-state:not(:empty) {
    padding: 0 14px;
  }
  .yt-state :global(.yt-job) {
    padding-bottom: 10px;
  }
</style>
