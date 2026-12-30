<script>
  // Settings > Integrations: the text files for OBS text sources. On/off is part of the settings
  // draft; the folder may be changed only from the computer running OpenWorship (the server
  // refuses it from anywhere else). The page for a browser source is in Settings > Outputs.
  import { api } from '../lib/api.js';
  import { tr } from '../lib/i18n.js';
  import Button from '../lib/ui/Button.svelte';

  // enabled: the dialog's draft; saved: what the server has.
  let { enabled = $bindable(false), saved = false, lang = 'en' } = $props();
  const t = (k) => tr(lang, k);

  const isLocal = ['127.0.0.1', 'localhost', '[::1]', '::1'].includes(location.hostname);
  let status = $state(null);
  let busy = $state(false);
  let err = $state('');
  let copied = $state('');

  // When the files are switched on or off: show the folder's state again.
  $effect(() => {
    void saved;
    setTimeout(refresh, 400);
  });

  async function refresh() {
    try {
      status = await api.obsTextStatus();
    } catch (e) {
      err = e.message;
    }
  }

  async function folder(action) {
    busy = true;
    err = '';
    try {
      status = await api.obsTextFolder(action);
    } catch (e) {
      err = e.message;
    } finally {
      busy = false;
    }
  }

  // navigator.clipboard needs a secure page (127.0.0.1 is; a phone on the LAN address isn't).
  async function copy(text, key) {
    try {
      await navigator.clipboard.writeText(text);
    } catch {
      const ta = document.createElement('textarea');
      ta.value = text;
      document.body.appendChild(ta);
      ta.select();
      document.execCommand('copy');
      ta.remove();
    }
    copied = key;
    setTimeout(() => copied === key && (copied = ''), 1500);
  }
</script>

<h4 class="ow-sec">{t('obs_files_title')}</h4>
<div class="ow-card">
  <label class="ow-row ow-row-click">
    <span class="ow-row-text">
      <span class="ow-row-title">{t('obs_files_enable')}</span>
      <span class="ow-row-hint">{t('obs_files_hint')}</span>
    </span>
    <input class="ow-switch" type="checkbox" bind:checked={enabled} />
  </label>
  {#if enabled && status}
    <div class="ow-row ow-stack">
      <div class="ow-kv" style="width: 100%;">
        <span class="ow-kv-label">{t('obs_folder')}</span>
        <code class="ow-kv-code wrap">{status.folder} {status.is_default ? t('obs_folder_default') : ''}</code>
        <Button variant="secondary" size="sm" onclick={() => copy(status.folder, 'folder')}>{copied === 'folder' ? t('obs_copied') : t('obs_copy')}</Button>
      </div>
      {#if isLocal}
        <div class="ow-actions">
          <Button variant="secondary" size="sm" disabled={busy} onclick={() => folder('pick')}>{t('obs_folder_choose')}</Button>
          {#if !status.is_default}
            <Button variant="secondary" size="sm" disabled={busy} onclick={() => folder('default')}>{t('obs_folder_reset')}</Button>
          {/if}
        </div>
      {:else}
        <p class="ow-note">{t('obs_folder_local_only')}</p>
      {/if}
      <details class="ow-details">
        <summary>{t('obs_files_list')}</summary>
        <div class="obs-files">
          <code>current.txt</code><span>{t('obs_file_current')}</span>
          <code>next.txt</code><span>{t('obs_file_next')}</span>
          <code>title.txt</code><span>{t('obs_file_title')}</span>
          <code>reference.txt</code><span>{t('obs_file_reference')}</span>
          <code>footer.txt</code><span>{t('obs_file_footer')}</span>
        </div>
      </details>
    </div>
  {/if}
</div>
{#if err || status?.error}
  <p class="ow-banner err">{t('obs_write_error').replace('{msg}', err || status.error)}</p>
{/if}

<style>
  .obs-files {
    margin: var(--sp-2) 0 var(--sp-1);
    display: grid;
    grid-template-columns: auto 1fr;
    gap: var(--sp-1) var(--sp-3);
    font-size: var(--text-xs);
    color: var(--text-1);
  }
  .obs-files code {
    display: inline;
    margin: 0;
    padding: 0;
    background: none;
    border: none;
    color: var(--accent-hover);
  }
</style>
