<script>
  // A song's or custom slide's words, for this service only (src/own_words.rs): one slide's, or all of
  // them, which can also change places, be left out or be shown once more. Slides that are the same (a
  // chorus) are changed together.
  import * as icons from '../../lib/icons.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Button from '../../lib/ui/Button.svelte';
  import Chip from '../../lib/ui/Chip.svelte';
  import Dialog from '../../lib/ui/Dialog.svelte';
  import FormatBar from '../../lib/ui/FormatBar.svelte';
  import { sectionTone } from '../../lib/chords.js';

  const { t, server, editors } = useConsole();
  const w = $derived(editors.words);
  const lines = (text) => Math.max(2, Math.min(9, text.split('\n').length));

  /** Saving changes what the hall sees at once. */
  const onScreen = $derived(server.mask === 'normal' && server.live?.item?.id === w?.id);

  function onkeydown(e) {
    if (w && (e.key === 'Enter' || e.code === 'KeyS') && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      editors.saveWords(w.changed);
    }
  }
</script>

<svelte:window {onkeydown} />

{#if w}
  <Dialog
    open
    class="words-dialog"
    title={t(w.only == null ? 'words_edit' : 'words_edit_slide')}
    info={t('words_hint')}
    infoLabel={t('info')}
    width={w.only == null ? '640px' : '560px'}
    closeLabel={t('close')}
    onClose={editors.closeWords}
  >
    <p class="dialog-subject">{#if w.only != null}<Chip tone={sectionTone(w.rows[w.only].section)} class="tag-pill">{w.rows[w.only].tag}</Chip>{/if}<span>{w.title}</span></p>
    <FormatBar {t} customTags={server.customFormatTags}>
    {#if w.only != null}
      <textarea class="input" data-autofocus aria-label={t('words_edit_slide')} readonly={w.saving} rows={Math.max(5, lines(w.texts[w.rows[w.only].same]))} bind:value={w.texts[w.rows[w.only].same]}></textarea>
    {:else}
      <div class="rows">
        {#each w.rows as row, i (row.key)}
          <div class="row">
            <Chip tone={sectionTone(row.section)} class="tag-pill">{row.tag}</Chip>
            <textarea class="input" aria-label={row.tag} readonly={w.saving} rows={lines(w.texts[row.same])} bind:value={w.texts[row.same]}></textarea>
            <div class="tools">
              <Button variant="ghost" size="xs" icon={icons.mdiArrowUp} title={t('move_up')} disabled={w.saving || i === 0} onclick={() => editors.moveWords(i, -1)} />
              <Button variant="ghost" size="xs" icon={icons.mdiArrowDown} title={t('move_down')} disabled={w.saving || i === w.rows.length - 1} onclick={() => editors.moveWords(i, 1)} />
              <Button variant="ghost" size="xs" icon={icons.mdiContentCopy} title={t('words_copy')} disabled={w.saving} onclick={() => editors.copyWords(i)} />
              <Button variant="ghost" size="xs" icon={icons.mdiClose} title={t('words_leave_out')} disabled={w.saving || w.rows.length < 2} onclick={() => editors.dropWords(i)} />
            </div>
          </div>
        {/each}
      </div>
    {/if}
    </FormatBar>
    {#if w.problem}
      <p class="problem" role="alert">{w.problem}</p>
      {#if w.changed}<Button variant="secondary" size="sm" class="words-reload" onclick={editors.reloadWords}>{t('words_reload')}</Button>{/if}
    {/if}
    {#snippet footer()}
      <Button variant="ghost" size="sm" class="btn subtle" onclick={editors.closeWords}>{t('cancel')}</Button>
      <Button variant="primary" size="sm" class="btn primary" disabled={w.saving} onclick={() => editors.saveWords(w.changed)}>{t(w.changed ? 'ask_save_anyway' : onScreen ? 'save_show' : 'save')}</Button>
    {/snippet}
  </Dialog>
{/if}

<style>
  @import './console.css';

  :global(.words-reload) {
    align-self: flex-start;
  }
  .rows {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .row {
    display: grid;
    grid-template-columns: 40px 1fr auto;
    align-items: start;
    gap: var(--sp-2);
  }
  .row textarea {
    min-width: 0;
  }
  .tools {
    display: grid;
    grid-template-columns: auto auto;
    gap: var(--sp-1);
  }
  .problem {
    margin: var(--sp-2) 0 0;
    font-size: var(--text-md);
    color: var(--warn-text);
  }
</style>
