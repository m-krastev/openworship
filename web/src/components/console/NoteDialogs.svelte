<script>
  // Two notes: on a service item (right-click > Edit Note…), and the team note on a slide (shown
  // here and on /stage, never on the projector).
  import { MAX_NOTE_CHARS } from '../../lib/slideNotes.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Button from '../../lib/ui/Button.svelte';
  import Dialog from '../../lib/ui/Dialog.svelte';

  const { t, editors } = useConsole();
</script>

<!-- Service Item Note Modal (via right-click -> Edit Note…) -->
{#if editors.note}
  <Dialog open title={`${t('edit_note').replace('…', '')} — ${editors.note.title}`} width="560px" closeLabel={t('close')} onClose={editors.closeNote}>
    <textarea class="input" data-autofocus rows="4" placeholder={t('note_placeholder')} bind:value={editors.note.notes}></textarea>
    {#snippet footer()}
      <Button variant="ghost" size="sm" class="btn subtle" onclick={editors.closeNote}>{t('cancel')}</Button>
      <Button variant="primary" size="sm" class="btn primary" onclick={editors.saveNote}>{t('save')}</Button>
    {/snippet}
  </Dialog>
{/if}

<!-- Team note on a slide (shown here and on /stage, never on the projector) -->
{#if editors.slideNote}
  <Dialog open title={`${t('team_note_title')} — ${editors.slideNote.title} · ${editors.slideNote.tag}`} width="560px" closeLabel={t('close')} onClose={editors.closeSlideNote}>
    <input
      class="input"
      type="text"
      maxlength={MAX_NOTE_CHARS}
      data-autofocus
      placeholder={t('team_note_placeholder')}
      bind:value={editors.slideNote.note}
      onkeydown={(e) => { if (e.key === 'Enter') { e.preventDefault(); editors.saveSlideNote(); } }}
    />
    <p class="hint">{t(`team_note_scope_${editors.slideNote.scope || 'item'}`)}</p>
    {#snippet footer()}
      <Button variant="ghost" size="sm" class="btn subtle" onclick={editors.closeSlideNote}>{t('cancel')}</Button>
      <Button variant="secondary" size="sm" class="btn" disabled={!editors.slideNote.had} onclick={() => editors.saveSlideNote('')}>{t('team_note_remove')}</Button>
      <Button variant="primary" size="sm" class="btn primary" onclick={() => editors.saveSlideNote()}>{t('save')}</Button>
    {/snippet}
  </Dialog>
{/if}

<style>
  @import './console.css';
</style>
