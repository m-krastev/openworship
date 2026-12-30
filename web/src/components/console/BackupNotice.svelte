<script>
  // A failed automatic backup (folder missing, disk full): a small notice, dismissed per failure.
  import { backupApi, failureText } from '../../lib/backups.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Button from '../../lib/ui/Button.svelte';

  const { t, dialogs } = useConsole();

  // A failed automatic backup (folder missing, disk full): a small notice, dismissed per failure.
  let backupNotice = $state(null);
  let backupNoticeDismissed = '';
  async function checkBackupNotice() {
    try {
      const n = await backupApi.notice();
      backupNotice = n?.failed && n.failed.at !== backupNoticeDismissed ? n.failed : null;
    } catch {
      /* the server is restarting: try again next time */
    }
  }
  $effect(() => {
    checkBackupNotice();
    const id = setInterval(checkBackupNotice, 60000);
    return () => clearInterval(id);
  });
</script>

{#if backupNotice && !dialogs.anyOpen() && !dialogs.openMenu && !dialogs.ctxMenu}
  <div class="backup-notice" role="status">
    <span title={backupNotice.error || ''}>{t('bk_notice_failed').replace('{msg}', failureText(t, backupNotice))}</span>
    <Button variant="ghost" size="sm" class="btn subtle" onclick={() => { backupNoticeDismissed = backupNotice.at; backupNotice = null; dialogs.openSettings('backups'); }}>{t('bk_notice_settings')}</Button>
    <Button variant="ghost" size="sm" class="btn subtle" onclick={() => { backupNoticeDismissed = backupNotice.at; backupNotice = null; }} ariaLabel={t('close')}>×</Button>
  </div>
{/if}

<style>
  @import './console.css';

  /* Bottom left, so it never covers the projector notice (bottom right) or Live controls. */
  .backup-notice {
    position: fixed;
    left: 16px;
    bottom: 16px;
    z-index: 890;
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    max-width: 520px;
    padding: var(--sp-2) var(--sp-3);
    font-size: var(--text-md);
    background: linear-gradient(var(--warn-tint), var(--warn-tint)), var(--surface-1);
    border: 1px solid var(--warn-line);
    border-radius: var(--r-md);
    box-shadow: var(--shadow-overlay);
  }
  .backup-notice span {
    flex: 1;
  }
</style>
