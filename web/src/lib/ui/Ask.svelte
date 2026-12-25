<script>
  import { question } from '../ask.js';
  import { tr } from '../i18n.js';
  import Button from './Button.svelte';
  import Dialog from './Dialog.svelte';

  /** The window for lib/ask.js: the question and its two buttons. One per page. */
  let { lang = 'bg' } = $props();

  // Nothing of the page behind acts while a question is open; Escape and Tab are the dialog's.
  function onKey(e) {
    if (e.key === 'Escape' || e.key === 'Tab') return;
    e.stopPropagation();
    // F5 comes from presentation clickers: it must not reload the page.
    if (e.key === 'F5' || e.ctrlKey || e.metaKey) e.preventDefault();
  }
</script>

{#if $question}
  {#key $question}
    {@const q = $question}
    <Dialog open role="alertdialog" class="ow-ask" label={q.text} width="440px" onClose={() => q.answer(false)} onkeydown={onKey}>
      <p class="ow-ask-text">{q.text}</p>
      {#snippet footer()}
        <!-- Where something is lost, Enter or Space alone must not do it. -->
        <Button variant="secondary" size="sm" data-autofocus={q.danger ? '' : undefined} data-answer="no" onclick={() => q.answer(false)}>{q.no || tr(lang, 'cancel')}</Button>
        <Button variant={q.danger ? 'danger' : 'primary'} size="sm" data-autofocus={q.danger ? undefined : ''} data-answer="yes" onclick={() => q.answer(true)}>{q.yes}</Button>
      {/snippet}
    </Dialog>
  {/key}
{/if}

<style>
  .ow-ask-text {
    margin: 0;
    line-height: var(--lh-md, 20px);
    white-space: pre-line;
    overflow-wrap: anywhere;
  }
</style>
