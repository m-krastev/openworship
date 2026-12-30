<script>
  // Show the display on… (OpenLP Settings > Screens).
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Button from '../../lib/ui/Button.svelte';
  import Dialog from '../../lib/ui/Dialog.svelte';

  const { t, display } = useConsole();
</script>

{#if display.picker}
  <Dialog open title={t('show_display_on')} width="560px" closeLabel={t('close')} onClose={() => (display.picker = null)}>
    <div class="col-gap">
      {#each display.picker.screens as sc, i}
        <label class="check screen-choice">
          <input type="radio" name="ow-screen" checked={display.picker.chosen === i} onchange={() => (display.picker.chosen = i)} />
          <span>{sc.label} — {sc.width}×{sc.height}{sc.primary ? ` (${t('screen_primary')})` : ''}</span>
        </label>
      {/each}
      {#if display.picker.note}<div class="hint">{display.picker.note}</div>{/if}
      {#if display.picker.error}<div class="hint" style="color: var(--live-text);">{display.picker.error}</div>{/if}
    </div>
    {#snippet footer()}
      <Button variant="ghost" size="sm" class="btn subtle" onclick={() => (display.picker = null)}>{t('cancel')}</Button>
      <Button variant="primary" size="sm" class="btn primary" onclick={() => display.launch(display.picker.screens[display.picker.chosen])}>{t('screen_open_fullscreen')}</Button>
    {/snippet}
  </Dialog>
{/if}

<style>
  @import './console.css';
</style>
