<script>
  // Quick search (Ctrl+K).
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Dialog from '../../lib/ui/Dialog.svelte';

  const { t, songs, search } = useConsole();
</script>

{#if search.open}
  <Dialog open class="omni-modal" label={t('quick_search')} width="560px" align="top" closeOnOutsideClick onClose={() => (search.open = false)}>
    <input
      bind:this={search.inputEl}
      class="input omni-input"
      data-autofocus
      placeholder={t('omni_placeholder')}
      bind:value={search.query}
      oninput={search.onInput}
      onkeydown={search.onSubmit}
    />
    <div class="omni-list">
      {#each search.songs as s}
        <button
          class="omni-item"
          onclick={() => { songs.open(s.id, false); search.open = false; }}
          ondblclick={() => { songs.open(s.id, true); search.open = false; }}
        >
          <strong>{s.title}</strong>
          <span>{s.snippet}</span>
        </button>
      {/each}
    </div>
  </Dialog>
{/if}

<style>
  @import './console.css';

  .omni-input {
    font-size: var(--text-lg);
    padding: var(--sp-2) var(--sp-3);
  }
  .omni-list {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    max-height: 45vh;
    overflow-y: auto;
  }
  .omni-item {
    text-align: left;
    background: var(--bg);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-md);
    padding: var(--sp-2) var(--sp-3);
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
  }
  .omni-item:hover {
    border-color: var(--accent);
  }
  .omni-item span {
    font-size: var(--text-xs);
    color: var(--text-2);
  }
</style>
