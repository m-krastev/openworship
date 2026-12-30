<script>
  // What the projector shows: the slide, or black, the theme or the desktop in its place. The same
  // buttons in both layouts: with their words in Show, `compact` in Classic's toolbar, where the
  // height belongs to the slides.
  import { api } from '../../lib/api.js';
  import { MASKS } from '../../lib/console/masks.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Keycap from '../../lib/ui/Keycap.svelte';
  import Icon from '../Icon.svelte';

  let { compact = false } = $props();
  const { t, server, keys } = useConsole();
</script>

<div class="mask-row" class:compact role="group" aria-label={t('live')}>
  {#each MASKS as m (m.mode)}
    {@const on = server.mask === m.mode}
    <button type="button" class="mask-btn mask-{m.mode}" class:on aria-pressed={on} title={m.key ? keys.tip(t(m.says), m.key) : t(m.says)} onclick={() => api.setMask(on ? 'normal' : m.mode)}>
      {#if compact}
        <Icon path={m.icon} size={16} />
      {:else}
        <span class="mask-top"><Icon path={m.icon} size={20} />{#if keys.of(m.key)}<Keycap key={keys.of(m.key)} />{/if}</span>
        <span class="mask-word">{t(m.word)}</span>
      {/if}
    </button>
  {/each}
</div>

<style>
  .mask-row {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: var(--sp-1);
    flex-shrink: 0;
    padding: var(--sp-2);
    border-top: 1px solid var(--line);
  }
  .mask-btn {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--sp-1);
    min-width: 0;
    min-height: 48px;
    /* No side padding: "Раб. плот" fits whole at 1280x800. */
    padding: var(--sp-1) 0;
    background: transparent;
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    font-size: var(--text-xs);
    line-height: var(--lh-xs);
    font-weight: 600;
    color: var(--text-2);
    touch-action: manipulation;
  }
  .mask-row.compact {
    display: flex;
    padding: 0;
    border-top: 0;
  }
  :global(.deck-toolbar.tight) .compact {
    gap: 0;
  }
  .compact .mask-btn {
    width: 32px;
    min-height: 32px;
    padding: 0;
  }
  .compact .mask-btn:not(.on) {
    border-color: transparent;
  }
  .mask-top {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
  }
  .mask-word {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .mask-btn:hover {
    background: var(--hover);
    color: var(--text-1);
  }
  /* The slide shows, as it should: marked, not coloured. */
  .mask-btn.on {
    color: var(--text-1);
    background: var(--surface-3);
    border-color: var(--text-3);
  }
  /* The hall doesn't see the slide. */
  .mask-btn.on:not(.mask-normal) {
    background: var(--warn-tint);
    border-color: var(--warn);
  }
</style>
