<script>
  // Tools > Phone remote: the QR code to scan.
  import { api } from '../../lib/api.js';
  import { authApi } from '../../lib/auth.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Button from '../../lib/ui/Button.svelte';
  import Dialog from '../../lib/ui/Dialog.svelte';

  const { t, server, dialogs } = useConsole();

  // Tools > Phone remote: whether a password is set, and a new QR picture (and pairing code)
  // every 4 minutes while it is open (codes last 5).
  let qrAuth = $state(null);
  let qrKey = $state(0);
  $effect(() => {
    if (!dialogs.qrOpen) return;
    qrKey = Date.now();
    authApi.status().then((st) => (qrAuth = st)).catch(() => (qrAuth = null));
    const timer = setInterval(() => (qrKey = Date.now()), 4 * 60 * 1000);
    return () => clearInterval(timer);
  });
</script>

{#if dialogs.qrOpen}
  <Dialog open class="qr-modal" title={t('qr_title')} width="340px" closeLabel={t('close')} closeOnOutsideClick onClose={() => (dialogs.qrOpen = false)}>
    <!-- With a password set, each picture carries a new one-time pairing code (5 minutes). -->
    <img src={`/api/qr.svg?k=${qrKey}`} alt={t('qr_code')} class="qr-img" />
    <p class="dlg-hint">{t('qr_hint')}</p>
    {#if server.info?.urls?.remote}
      <code class="qr-url">{server.info.urls.remote}</code>
    {/if}
    {#if qrAuth?.password_set}
      <p class="dlg-hint">{t('qr_pair_hint')}</p>
    {:else if qrAuth}
      <p class="qr-warn">{t('qr_open_warning')}</p>
      <Button variant="secondary" size="sm" class="btn" onclick={() => { dialogs.qrOpen = false; dialogs.openSettings('network'); }}>{t('qr_set_password')}</Button>
    {/if}
    {#snippet footer()}
      <Button variant="secondary" size="sm" class="btn" onclick={() => (dialogs.qrOpen = false)}>{t('close')}</Button>
    {/snippet}
  </Dialog>
{/if}

<style>
  @import './console.css';

  :global(.qr-modal .ow-dialog-body) {
    align-items: center;
    text-align: center;
  }
  .qr-img {
    width: 210px;
    height: 210px;
    border-radius: var(--r-md);
    background: #fff;
    padding: var(--sp-2);
  }
  .qr-warn {
    margin: 0;
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--r-sm);
    font-size: var(--text-md);
    background: var(--warn-tint);
    border: 1px solid var(--warn-line);
    color: var(--warn-text);
  }
  .qr-url {
    font-size: var(--text-md);
    color: var(--accent-hover);
    word-break: break-all;
  }
</style>
