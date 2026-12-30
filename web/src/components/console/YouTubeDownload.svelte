<script>
  // Media tab > Video and audio: a link to a YouTube video, which becomes a file in the library,
  // with its picture or only as sound.
  import { useConsole } from '../../lib/console/console.svelte.js';
  import { isLocalConsole } from '../../lib/screens.js';
  import { errorText, qualities } from '../../lib/youtube.js';
  import Button from '../../lib/ui/Button.svelte';
  import Field from '../../lib/ui/Field.svelte';
  import YouTubeProgress from './YouTubeProgress.svelte';

  const { t, youtube, dialogs } = useConsole();
  const choices = $derived(qualities(youtube.status?.format));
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
      <select class="input" aria-label={t('yt_want')} bind:value={() => youtube.wanted ?? Math.min(youtube.status?.lines ?? 1080, choices[0]), (v) => (youtube.want = v)}>
        {#each choices as n (n)}<option value={n}>{t('media_kind_video')} {n}p</option>{/each}
        <option value="sound">{t('media_audio_only')}</option>
      </select>
      <Button variant="primary" size="sm" type="submit" disabled={!youtube.link.trim() || youtube.asking}>{t('yt_download')}</Button>
    </form>
  {/if}
{/if}
{#if !(why && youtube.refused)}<YouTubeProgress />{/if}

<style>
  @import './console.css';

  .yt-form {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
  }
  .yt-form select {
    flex: 1;
    min-width: 0;
  }
  .yt-why {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    font-size: var(--text-md);
    color: var(--text-2);
  }
  .yt-form :global(.yt-link) {
    flex: 1 0 100%;
  }
</style>
