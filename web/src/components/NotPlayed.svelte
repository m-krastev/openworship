<script>
  // The files mpv couldn't play, in the player bar and the Media tab, until something else plays. A
  // playlist (or a song with several tracks) goes on: then they were skipped.
  import { mediaLabel } from '../lib/items.js';

  let { mpv, item = null, t } = $props();
  const lines = $derived(
    [true, false].flatMap((missing) => {
      const names = (mpv?.not_played ?? [])
        .filter((n) => n.missing === missing)
        .map((n) => mediaLabel(n.path, n.path === item?.media_path ? item.title : ''));
      const key = `${mpv?.playing ? 'skipped' : 'not_played'}_${missing ? 'missing' : 'broken'}`;
      return names.length ? [t(key).replace('{name}', () => names.join(', '))] : [];
    })
  );
</script>

{#each lines as line (line)}
  <div class="not-played" role="alert" title={line}>{line}</div>
{/each}

<style>
  .not-played {
    display: -webkit-box;
    flex-shrink: 0;
    overflow: hidden;
    overflow-wrap: anywhere;
    color: var(--live-text);
    font-size: var(--text-md);
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
  }
</style>
