<script>
  // What is new in the version that is out: its number and the first lines of its notes, as text.
  import { useConsole } from '../../lib/console/console.svelte.js';
  import { noteLines } from '../../lib/updates.js';

  let { release } = $props();
  const { t, server } = useConsole();
  const lines = $derived(noteLines(release.notes, server.lang));
</script>

<div class="update-details">
  <strong>{t('up_available').replace('{v}', release.version)}</strong>
  {#if lines.length}
    <ul>
      {#each lines as line}<li><span>{line}</span></li>{/each}
    </ul>
  {/if}
</div>

<style>
  .update-details {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    font-size: var(--text-sm);
    line-height: var(--lh-sm);
  }
  strong {
    font-size: var(--text-md);
    font-weight: 600;
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    margin: 0;
    padding: 0 0 0 var(--sp-4);
    color: var(--text-2);
  }
  /* A long entry is cut after three lines; the download page and GitHub have the rest. */
  li span {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    overflow: hidden;
    overflow-wrap: anywhere;
  }
</style>
