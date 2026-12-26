<script>
  // What is going on with YouTube, or how the last thing ended: in the Media tab about a video, in
  // Settings > Integrations about yt-dlp.
  import * as icons from '../../lib/icons.js';
  import { isLocalConsole } from '../../lib/screens.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import { errorText, fraction, needsSettings, sizeText } from '../../lib/youtube.js';
  import Button from '../../lib/ui/Button.svelte';

  let { inSettings = false } = $props();
  const { t, youtube, dialogs } = useConsole();

  const job = $derived(youtube.job);
  const code = $derived(youtube.refused || (job?.phase === 'failed' ? job.error : ''));
  const said = $derived.by(() => {
    if (youtube.running) return job.programs ? t('yt_getting') : job.phase === 'downloading' ? job.title : t(`yt_${job.phase}`);
    if (code) return errorText(t, code);
    if (job?.phase !== 'done') return '';
    return job.programs ? t('yt_got') : t('yt_done').replace('{title}', () => job.title);
  });
</script>

{#if said && (youtube.running || youtube.refused || inSettings === !!job.programs)}
  <div class="yt-job" class:bad={code} role="status">
    <div class="yt-line">
      <span class="yt-said" title={code ? (job?.detail ?? '') : said}>{said}</span>
      {#if youtube.running && sizeText(t, job)}<span class="row-muted">{sizeText(t, job)}</span>{/if}
      {#if youtube.running}
        {#if isLocalConsole || (youtube.status.allowed && !job.programs)}
          <Button variant="secondary" size="sm" onclick={youtube.cancel}>{t('cancel')}</Button>
        {/if}
      {:else}
        <Button variant="ghost" size="sm" iconOnly icon={icons.mdiClose} title={t('close')} onclick={youtube.cancel} />
      {/if}
    </div>
    {#if !inSettings && isLocalConsole && needsSettings(code)}
      <Button variant="secondary" size="sm" onclick={() => dialogs.openSettings('youtube')}>{t('yt_set_up')}</Button>
    {/if}
    {#if youtube.running}<progress value={fraction(job)}></progress>{/if}
    {#if job?.phase === 'done' && job.small}<div class="row-muted">{t('yt_small').replace('{n}', job.lines)}</div>{/if}
  </div>
{/if}

<style>
  .yt-job {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: var(--text-sm);
  }
  .yt-line {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .yt-said {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .bad .yt-said {
    color: #f87171;
  }
  .row-muted {
    color: var(--muted);
    font-size: var(--text-xs);
    flex-shrink: 0;
  }
  progress {
    width: 100%;
    height: 6px;
    accent-color: var(--accent);
  }
</style>
