<script>
  // "New version": a few quiet words in the menu bar, where they cover nothing, also while a slide
  // is live. What is new and the buttons come only when the operator clicks them.
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Button from '../../lib/ui/Button.svelte';
  import Popover from '../../lib/ui/Popover.svelte';
  import UpdateDetails from './UpdateDetails.svelte';

  const { t, server, updates } = useConsole();
  let open = $state(false);
</script>

{#if updates.notice}
  <Popover bind:open width="400px" label={t('up_notice').replace('{v}', updates.notice.version)}>
    {#snippet trigger(props)}
      <button type="button" class="update-notice" class:open {...props}>{t('up_notice').replace('{v}', updates.notice.version)}</button>
    {/snippet}
    <div class="update-body">
      <UpdateDetails release={updates.notice} />
      <span class="installed">{t('up_installed').replace('{v}', server.info?.version ?? '')}</span>
      <div class="update-buttons">
        <Button variant="ghost" size="sm" onclick={() => { open = false; updates.dismiss(); }}>{t('up_hide')}</Button>
        <Button variant="primary" size="sm" onclick={() => { open = false; updates.openDownloadPage(); }}>{t('up_download')}</Button>
      </div>
    </div>
  </Popover>
{/if}

<style>
  .update-notice {
    height: 24px;
    margin-right: var(--sp-2);
    padding: 0 var(--sp-2);
    background: transparent;
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    color: var(--text-2);
    font-size: var(--text-xs);
    line-height: 1;
    white-space: nowrap;
  }
  .update-notice:hover,
  .update-notice.open {
    background: var(--surface-3);
    color: var(--text-1);
  }
  .update-body {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  .installed {
    font-size: var(--text-md);
    color: var(--text-2);
  }
  .update-buttons {
    display: flex;
    justify-content: space-between;
    gap: var(--sp-2);
  }
</style>
