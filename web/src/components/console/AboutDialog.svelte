<script>
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Button from '../../lib/ui/Button.svelte';
  import Dialog from '../../lib/ui/Dialog.svelte';
  import UpdateDetails from './UpdateDetails.svelte';

  const { t, server, themes, dialogs, updates } = useConsole();

  function close() {
    dialogs.aboutOpen = false;
    updates.result = '';
  }
</script>

{#if dialogs.aboutOpen}
  <Dialog open title="OpenWorship" width="560px" closeLabel={t('close')} closeOnOutsideClick onClose={close}>
    <p class="hint">
      {t('about_desc')}<br />
      {t('data_dir')}: <code>{server.info?.data_dir}</code><br />
      {t('loaded')}: {t('about_counts').replace('{songs}', String(server.info?.song_count)).replace('{bibles}', String(server.info?.bible_count)).replace('{themes}', String(server.info?.theme_count ?? themes.list.length))}
    </p>
    <div class="version">
      <span>{t('up_version')} <b>{server.info?.version}</b></span>
      {#if updates.local}
        <Button variant="secondary" size="sm" loading={updates.checking} onclick={updates.check}>{t('up_check')}</Button>
      {/if}
    </div>
    <p class="result" role="status">{updates.result ? t(updates.result) : ''}</p>
    {#if updates.latest}
      <div class="newer">
        <UpdateDetails release={updates.latest} />
        <Button variant="secondary" size="sm" onclick={updates.openDownloadPage}>{t('up_download')}</Button>
      </div>
    {/if}
    {#snippet footer()}
      <Button variant="primary" size="sm" class="btn primary" onclick={close}>{t('ok')}</Button>
    {/snippet}
  </Dialog>
{/if}

<style>
  @import './console.css';

  .version {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
    min-height: var(--h-sm);
  }
  .result:empty {
    display: none;
  }
  .result {
    font-size: var(--text-sm);
    line-height: var(--lh-sm);
    color: var(--text-2);
  }
  .newer {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--sp-3);
    padding: var(--sp-3);
    border: 1px solid var(--line);
    border-radius: var(--r-md);
  }
</style>
