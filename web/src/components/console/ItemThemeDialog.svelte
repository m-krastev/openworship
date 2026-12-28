<script>
  // Change Item Theme (OpenLP service item "Change Item Theme").
  import { api } from '../../lib/api.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Button from '../../lib/ui/Button.svelte';
  import Dialog from '../../lib/ui/Dialog.svelte';

  const { t, themes, dialogs } = useConsole();
</script>

{#if dialogs.itemTheme}
  <Dialog open title={t('change_item_theme')} width="480px" closeLabel={t('close')} onClose={() => (dialogs.itemTheme = null)}>
    <p class="dialog-subject"><span>{dialogs.itemTheme.title}</span></p>
    <select class="input" aria-label={t('change_item_theme')} bind:value={dialogs.itemTheme.theme}>
      <option value="">{t('theme_default_option')}</option>
      {#each themes.list as th (th.name)}
        <option value={th.name}>{th.name}</option>
      {/each}
    </select>
    {#snippet footer()}
      <Button variant="ghost" size="sm" class="btn subtle" onclick={() => (dialogs.itemTheme = null)}>{t('cancel')}</Button>
      <Button variant="primary" size="sm" class="btn primary" onclick={async () => { const m = dialogs.itemTheme; dialogs.itemTheme = null; await api.applyItemTheme('service', m.theme || null, m.id); }}>{t('apply')}</Button>
    {/snippet}
  </Dialog>
{/if}

<style>
  @import './console.css';
</style>
