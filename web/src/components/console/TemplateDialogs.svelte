<script>
  // File > Save as Template… and New from Template > Manage Templates….
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Button from '../../lib/ui/Button.svelte';
  import Dialog from '../../lib/ui/Dialog.svelte';
  import EmptyState from '../../lib/ui/EmptyState.svelte';
  import * as icons from '../../lib/icons.js';

  const { t, templates } = useConsole();

  let renaming = $state(null); // { name, to }
  const focus = (el) => el.select();

  async function rename() {
    if (renaming && (await templates.rename(renaming.name, renaming.to))) renaming = null;
  }
  function close() {
    renaming = null;
    templates.manageOpen = false;
  }
</script>

{#if templates.saving != null}
  <Dialog open class="template-save" title={t('tpl_save_title')} info={t('tpl_save_hint')} infoLabel={t('info')} width="460px" closeLabel={t('close')} onClose={templates.closeSave}>
    <input
      class="input"
      type="text"
      maxlength="80"
      data-autofocus
      aria-label={t('tpl_name')}
      placeholder={t('tpl_name_ph')}
      bind:value={templates.saving}
      onkeydown={(e) => { if (e.key === 'Enter') { e.preventDefault(); templates.save(); } }}
    />
    {#snippet footer()}
      <Button variant="ghost" size="sm" onclick={templates.closeSave}>{t('cancel')}</Button>
      <Button variant="primary" size="sm" disabled={!templates.saving.trim() || templates.busy} onclick={templates.save}>{t('save')}</Button>
    {/snippet}
  </Dialog>
{/if}

{#if templates.manageOpen}
  <Dialog
    open
    class="template-manage"
    title={t('tpl_manage_title')}
    width="560px"
    closeLabel={t('close')}
    onClose={close}
    onEscape={() => { if (renaming) renaming = null; else close(); }}
  >
    {#each templates.list as { name } (name)}
      <div class="tpl-row">
        {#if renaming?.name === name}
          <input
            class="input"
            type="text"
            maxlength="80"
            aria-label={t('tpl_name')}
            bind:value={renaming.to}
            {@attach focus}
            onkeydown={(e) => { if (e.key === 'Enter') { e.preventDefault(); rename(); } }}
          />
          <Button variant="ghost" size="sm" onclick={() => (renaming = null)}>{t('cancel')}</Button>
          <Button variant="primary" size="sm" disabled={!renaming.to.trim()} onclick={rename}>{t('save')}</Button>
        {:else}
          <span class="tpl-name" title={name}>{name}</span>
          <Button variant="secondary" size="sm" onclick={() => (renaming = { name, to: name })}>{t('tpl_rename')}</Button>
          <Button variant="ghost" size="sm" onclick={() => templates.remove(name)}>{t('tpl_delete')}</Button>
        {/if}
      </div>
    {:else}
      <EmptyState icon={icons.mdiPlaylistPlay} message={t('tpl_none')} />
    {/each}
  </Dialog>
{/if}

<style>
  @import './console.css';

  .tpl-row {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-height: 44px;
    border-bottom: 1px solid var(--line);
  }
  .tpl-row:last-child {
    border-bottom: 0;
  }
  .tpl-name {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
