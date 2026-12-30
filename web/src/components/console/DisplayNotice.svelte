<script>
  // The projector window could not open by itself: why, and a button that does it. Hidden while a
  // dialog is open, so it never covers the dialog's buttons; it comes back after.
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Button from '../../lib/ui/Button.svelte';

  const { t, dialogs, display } = useConsole();
</script>

{#if display.notice && !dialogs.anyOpen() && !dialogs.openMenu && !dialogs.ctxMenu}
  <div class="display-notice" role="status">
    <span>{display.notice.text}</span>
    {#if display.notice.open}
      <Button variant="primary" size="sm" class="btn primary" onclick={() => display.openRemembered(display.notice.open)}>{t('display_open_now')}</Button>
    {:else if display.notice.pick}
      <Button variant="primary" size="sm" class="btn primary" onclick={() => { display.notice = null; display.openPicker(); }}>{t('show_display_on')}…</Button>
    {:else if display.notice.extend}
      <Button variant="primary" size="sm" class="btn primary" onclick={display.extend}>{t('display_extend')}</Button>
    {/if}
    <Button variant="ghost" size="sm" class="btn subtle" onclick={() => (display.notice = null)} ariaLabel={t('close')}>×</Button>
  </div>
{/if}

<style>
  @import './console.css';

  .display-notice {
    font-size: var(--text-md);
    position: fixed;
    right: 16px;
    bottom: 16px;
    z-index: 900;
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    max-width: 560px;
    padding: var(--sp-2) var(--sp-3);
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-md);
    box-shadow: var(--shadow-overlay);
  }
  .display-notice span {
    flex: 1;
  }
</style>
