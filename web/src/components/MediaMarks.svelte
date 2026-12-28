<script>
  // Beside an item's title in the service, Preview and Live: that a video or audio is only heard, that
  // it repeats, and that a song's words were changed for this service only.
  import { mdiMusicNote, mdiPencilOutline, mdiRepeat } from '../lib/icons.js';
  import { soundOnly } from '../lib/player.js';
  import Icon from './Icon.svelte';

  let { item, t, size = 14 } = $props();
  const media = $derived(item?.kind === 'media');
  const marks = $derived(
    [
      [item?.own_words, mdiPencilOutline, 'words_own'],
      [media && soundOnly(item), mdiMusicNote, 'media_audio_only'],
      [media && item.play?.loop, mdiRepeat, 'media_loop']
    ].filter(([on]) => on)
  );
</script>

{#each marks as [, icon, name] (name)}
  <span class="media-mark" role="img" aria-label={t(name)} title={t(name)}><Icon path={icon} {size} /></span>
{/each}

<style>
  .media-mark {
    display: inline-flex;
    flex-shrink: 0;
    color: var(--text-2);
  }
</style>
