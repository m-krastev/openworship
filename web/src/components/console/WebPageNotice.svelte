<script>
  // Live: the web page isn't on the projector, why, and what can be done about it. (The projector
  // shows the background meanwhile.) Stands where only the slide list gives way, like
  // LiveBackgroundNotice.
  import { api } from '../../lib/api.js';
  import * as icons from '../../lib/icons.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import { canShowAnyway } from '../../lib/webPage.js';
  import Button from '../../lib/ui/Button.svelte';
  import Icon from '../Icon.svelte';

  const { t, server, webPages } = useConsole();
  const failed = $derived(server.webPage?.state === 'failed' ? server.webPage.why : null);
</script>

{#if server.webPage?.state === 'checking'}
  <div class="web-notice" role="status"><Icon path={icons.mdiWeb} size={16} /><span>{t('web_checking')}</span></div>
{:else if failed}
  <div class="web-notice failed" role="status">
    <Icon path={icons.mdiWeb} size={16} />
    <span><strong>{t('web_failed')}</strong> {t(`web_why_${failed}`)}</span>
    <div class="web-notice-buttons">
      {#if failed === 'refuses'}
        <Button variant="secondary" size="sm" onclick={webPages.liveInWindow}>{t('web_in_window')}</Button>
      {:else}
        <Button variant="secondary" size="sm" onclick={() => api.retryWebPage()}>{t(failed === 'closed' ? 'web_open_again' : 'web_retry')}</Button>
      {/if}
      {#if canShowAnyway(failed)}
        <Button variant="ghost" size="sm" title={t('web_anyway_hint')} onclick={() => api.retryWebPage(true)}>{t('web_anyway')}</Button>
      {/if}
    </div>
  </div>
{/if}

<style>
  .web-notice {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2) var(--sp-2);
    flex-shrink: 0;
    padding: var(--sp-1) var(--sp-2);
    border-top: 1px solid var(--line);
    font-size: var(--text-md);
    color: var(--text-1);
  }
  .web-notice.failed {
    background: var(--warn-tint);
  }
  .web-notice span {
    flex: 1;
    min-width: 0;
  }
  .web-notice strong {
    font-weight: 600;
  }
  .web-notice-buttons {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
    width: 100%;
  }
</style>
