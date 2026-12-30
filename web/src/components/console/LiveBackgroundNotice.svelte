<script>
  // Live: a picture is in place of the theme's background, and the button that puts it back.
  // Takes no room otherwise. It goes by itself when another item goes live, so it stands where
  // only the slide list or empty room gives way: Black and Theme never move under the mouse.
  import { api } from '../../lib/api.js';
  import * as icons from '../../lib/icons.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Button from '../../lib/ui/Button.svelte';
  import Icon from '../Icon.svelte';

  const { t, server } = useConsole();
</script>

{#if server.liveBackground}
  <div class="live-bg" role="status">
    <Icon path={icons.mdiImageOutline} size={16} />
    <span>{t('live_bg_on')}</span>
    <Button variant="secondary" size="sm" title={t('live_bg_reset_hint')} onclick={() => api.resetLiveBackground()}>{t('live_bg_reset')}</Button>
  </div>
{/if}

<style>
  .live-bg {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    flex-shrink: 0;
    padding: var(--sp-1) var(--sp-2);
    border-top: 1px solid var(--line);
    font-size: var(--text-md);
    color: var(--text-1);
  }
  .live-bg span {
    flex: 1;
    min-width: 0;
  }
</style>
