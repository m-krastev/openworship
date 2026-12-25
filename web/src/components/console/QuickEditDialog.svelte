<script>
  // Quick Edit: one slide's text.
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Button from '../../lib/ui/Button.svelte';
  import Dialog from '../../lib/ui/Dialog.svelte';

  const { t, editors } = useConsole();
</script>

{#if editors.quickEdit}
  <Dialog open title={`${t('quick_edit_slide')} — ${editors.quickEdit.tag}`} width="560px" closeLabel={t('close')} onClose={editors.closeQuickEdit}>
    <p class="hint">{t('quick_edit_hint')}</p>
    <textarea class="input" data-autofocus rows="7" bind:value={editors.quickEdit.rawText}></textarea>
    {#snippet footer()}
      <Button variant="ghost" size="sm" class="btn subtle" onclick={editors.closeQuickEdit}>{t('cancel')}</Button>
      <Button variant="primary" size="sm" class="btn primary" onclick={editors.saveQuickEdit}>{t('save')}</Button>
    {/snippet}
  </Dialog>
{/if}

<style>
  @import './console.css';
</style>
