<script>
  // What is going on with YouTube, or how the last thing ended: in the Media tab about a video, in
  // Settings > Integrations about yt-dlp.
  import * as icons from '../../lib/icons.js';
  import { isAudioFile } from '../../lib/player.js';
  import { isLocalConsole } from '../../lib/screens.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import { errorText, failedText, fraction, maybeOptions, needsSettings, sizeText } from '../../lib/youtube.js';
  import Button from '../../lib/ui/Button.svelte';

  let { inSettings = false } = $props();
  const { t, youtube, dialogs, media } = useConsole();

  const job = $derived(youtube.job);
  // What this console was refused comes before how the last thing ended; each in its own place.
  const refused = $derived(youtube.refused?.programs === inSettings ? youtube.refused : null);
  const ended = $derived(!youtube.running && !refused && !!job?.programs === inSettings ? job : null);
  const code = $derived(refused ? refused.code : ended?.phase === 'failed' ? ended.error : '');
  const said = $derived.by(() => {
    if (youtube.running) return job.programs ? t('yt_getting') : job.phase === 'downloading' ? job.title : t(`yt_${job.phase}`);
    if (refused) return errorText(t, code);
    if (code) return failedText(t, ended);
    if (ended?.phase !== 'done') return '';
    return ended.programs ? t('yt_got') : t(ended.kept ? 'yt_kept' : 'yt_done').replace('{title}', () => ended.title);
  });
</script>

{#if said}
  <div class="yt-job" class:bad={code} role="status">
    <div class="yt-line">
      <span class="yt-said" title={code ? (ended?.detail ?? '') : said}>{said}</span>
      {#if youtube.running && sizeText(t, job)}<span class="row-muted">{sizeText(t, job)}</span>{/if}
      {#if youtube.running}
        {#if isLocalConsole || (youtube.status.allowed && !job.programs)}
          <Button variant="secondary" size="sm" onclick={youtube.cancel}>{t('cancel')}</Button>
        {/if}
      {:else}
        <Button variant="ghost" size="sm" iconOnly icon={icons.mdiClose} title={t('close')} onclick={youtube.dismiss} />
      {/if}
    </div>
    {#if maybeOptions(ended)}<div class="row-muted">{t('yt_options_set')}</div>{/if}
    {#if !inSettings && code}
      <div class="yt-buttons">
        {#if !refused && youtube.again}<Button variant="secondary" size="sm" disabled={youtube.asking} onclick={youtube.retry}>{t('yt_again')}</Button>{/if}
        {#if isLocalConsole && (needsSettings(code) || maybeOptions(ended))}
          <Button variant="secondary" size="sm" onclick={() => dialogs.openSettings('youtube')}>{t('yt_set_up')}</Button>
        {/if}
      </div>
    {/if}
    {#if !inSettings && ended?.path && (ended.id !== youtube.selected || ended.path !== media.path)}
      <Button variant="secondary" size="sm" onclick={youtube.select}>{t('yt_show')}</Button>
    {/if}
    {#if youtube.running}<progress value={fraction(job)}></progress>{/if}
    {#if ended?.kept && !isAudioFile(ended.path)}<div class="row-muted">{t('yt_kept_hint')}</div>{/if}
    {#if ended?.phase === 'done' && ended.small}<div class="row-muted">{t('yt_small').replace('{n}', ended.lines)}</div>{/if}
  </div>
{/if}

<style>
  .yt-job {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    font-size: var(--text-md);
  }
  .yt-line {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }
  .yt-buttons {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
  .yt-buttons:empty {
    display: none;
  }
  .yt-buttons > :global(*) {
    flex: 1;
  }
  .yt-said {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .bad .yt-said {
    color: var(--live-text);
  }
  .row-muted {
    color: var(--text-2);
    font-size: var(--text-xs);
    flex-shrink: 0;
  }
  progress {
    width: 100%;
    height: 6px;
    accent-color: var(--accent);
  }
</style>
