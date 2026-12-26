<script>
  // Media tab > Video and audio: a link to a YouTube video, which becomes a file in the library.
  import { useConsole } from '../../lib/console/console.svelte.js';
  import { isLocalConsole } from '../../lib/screens.js';
  import { errorText } from '../../lib/youtube.js';
  import Button from '../../lib/ui/Button.svelte';
  import Field from '../../lib/ui/Field.svelte';
  import YouTubeProgress from './YouTubeProgress.svelte';

  const { t, youtube, dialogs } = useConsole();
  const why = $derived(!youtube.status ? '' : !youtube.status.allowed ? 'not_allowed' : !youtube.status.ready ? 'no_program' : '');
</script>

{#if youtube.open && !youtube.running}
  {#if why}
    <div class="yt-why">
      {errorText(t, why)}
      {#if why === 'no_program' && isLocalConsole}
        <Button variant="secondary" size="sm" onclick={() => dialogs.openSettings('youtube')}>{t('yt_set_up')}</Button>
      {/if}
    </div>
  {:else}
    <form class="yt-form" onsubmit={(e) => { e.preventDefault(); youtube.download(); }}>
      <Field size="sm" class="yt-link" placeholder={t('yt_link')} aria-label={t('yt_link')} bind:value={youtube.link} />
      <Button variant="primary" size="sm" type="submit" disabled={!youtube.link.trim() || youtube.asking}>{t('yt_download')}</Button>
    </form>
  {/if}
{/if}
{#if !(why && youtube.refused)}<YouTubeProgress />{/if}

<style>
  .yt-form {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .yt-why {
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: var(--text-sm);
    color: var(--muted);
  }
  .yt-form :global(.yt-link) {
    flex: 1;
    min-width: 0;
  }
</style>
