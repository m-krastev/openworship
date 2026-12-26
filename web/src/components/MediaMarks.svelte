<script>
  // Beside the title of a video or audio in the service, Preview and Live: that it is only heard,
  // and that it repeats.
  import { mdiMusicNote, mdiRepeat } from '../lib/icons.js';
  import { soundOnly } from '../lib/player.js';
  import Icon from './Icon.svelte';

  let { item, t, size = 14 } = $props();
  const marks = $derived(
    item?.kind !== 'media'
      ? []
      : [
          [soundOnly(item), mdiMusicNote, 'media_audio_only'],
          [item.play?.loop, mdiRepeat, 'media_loop']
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
