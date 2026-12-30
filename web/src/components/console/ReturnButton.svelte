<script>
  // Something from outside the service is live (a passage asked for in the middle of a song): one
  // press goes back to the slide where the service was left.
  import { api } from '../../lib/api.js';
  import * as icons from '../../lib/icons.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Icon from '../Icon.svelte';
  import Keycap from '../../lib/ui/Keycap.svelte';

  const { t, server, keys } = useConsole();
  const label = $derived(server.returnTo && t('return_to').replace('{title}', server.returnTo.title));
</script>

{#if server.returnTo}
  <div class="return-bar">
    <button type="button" class="return-btn" title={label} onclick={() => api.liveReturn()}>
      <Icon path={icons.mdiArrowLeft} size={16} />
      <span class="return-title">{label}</span>
      {#if server.returnTo.tag}<span class="return-tag">{server.returnTo.tag}</span>{/if}
      {#if keys.of('return_live')}<Keycap key={keys.of('return_live')} />{/if}
    </button>
  </div>
{/if}

<style>
  .return-bar {
    flex-shrink: 0;
    padding: var(--sp-1) var(--sp-2);
  }
  .return-btn {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    width: 100%;
    min-height: 40px;
    padding: 0 var(--sp-3);
    background: var(--accent-tint);
    border: 1px solid var(--accent);
    border-radius: var(--r-sm);
    font-size: var(--text-md);
    font-weight: 600;
    color: var(--text-1);
    touch-action: manipulation;
  }
  .return-btn:hover {
    background: color-mix(in srgb, var(--accent) 28%, transparent);
  }
  .return-title {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-align: left;
  }
  .return-tag {
    flex-shrink: 0;
    color: var(--text-2);
  }
</style>
