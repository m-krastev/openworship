<script>
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Button from '../../lib/ui/Button.svelte';
  import Dialog from '../../lib/ui/Dialog.svelte';

  const { t, server, themes, dialogs } = useConsole();
</script>

{#if dialogs.aboutOpen}
  <Dialog open title="OpenWorship" width="560px" closeLabel={t('close')} closeOnOutsideClick onClose={() => (dialogs.aboutOpen = false)}>
    <p class="hint">
      {t('about_desc')}<br />
      {t('data_dir')}: <code>{server.info?.data_dir}</code><br />
      {t('loaded')}: {t('about_counts').replace('{songs}', String(server.info?.song_count)).replace('{bibles}', String(server.info?.bible_count)).replace('{themes}', String(server.info?.theme_count ?? themes.list.length))}
    </p>
    {#snippet footer()}
      <Button variant="primary" size="sm" class="btn primary" onclick={() => (dialogs.aboutOpen = false)}>{t('ok')}</Button>
    {/snippet}
  </Dialog>
{/if}

<style>
  @import './console.css';
</style>
