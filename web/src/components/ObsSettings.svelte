<script>
  // Settings > OBS: the browser-source address, and the text files for OBS text sources
  // (on/off is part of the settings draft; the folder is changed right away, and only from
  // the computer running OpenWorship: the server refuses it from anywhere else).
  import { api } from '../lib/api.js';
  import { tr } from '../lib/i18n.js';
  import Button from '../lib/ui/Button.svelte';

  // enabled: the dialog's draft; saved: what the server has (it changes after Apply / OK).
  let { enabled = $bindable(false), saved = false, info = null, lang = 'en' } = $props();
  const t = (k) => tr(lang, k);

  const isLocal = ['127.0.0.1', 'localhost', '[::1]', '::1'].includes(location.hostname);
  let status = $state(null);
  let busy = $state(false);
  let err = $state('');
  let copied = $state('');

  let localUrl = $derived(info?.port ? `http://127.0.0.1:${info.port}/obs` : `${location.origin}/obs`);
  let lanUrl = $derived(info?.urls?.obs || '');

  // After Apply / OK the files are switched on or off: show the folder's state again.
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

<h4 class="ow-sec">{t('obs_browser_title')}</h4>
<div class="ow-card ow-card-pad">
  <p class="ow-note" style="margin: 0 0 10px;">{t('obs_browser_hint')}</p>
  <div class="ow-kv">
    <span class="ow-kv-label">{t('obs_url_this_pc')}</span>
    <code class="ow-kv-code">{localUrl}</code>
    <Button variant="secondary" size="sm" onclick={() => copy(localUrl, 'local')}>{copied === 'local' ? t('obs_copied') : t('obs_copy')}</Button>
    {#if lanUrl && lanUrl !== localUrl}
      <span class="ow-kv-label">{t('obs_url_other_pc')}</span>
      <code class="ow-kv-code">{lanUrl}</code>
      <Button variant="secondary" size="sm" onclick={() => copy(lanUrl, 'lan')}>{copied === 'lan' ? t('obs_copied') : t('obs_copy')}</Button>
    {/if}
  </div>
  <details class="ow-details" style="margin-top: 10px;">
    <summary>{t('obs_options_hint')}</summary>
    <div class="obs-files">
      <code>box=1</code><span>{t('obs_opt_box')}</span>
      <code>pos=top</code><span>{t('obs_opt_pos')} <code>pos=middle</code></span>
      <code>align=left</code><span>{t('obs_opt_align')} <code>align=right</code></span>
      <code>size=6</code><span>{t('obs_opt_size')}</span>
      <code>ref=0</code><span>{t('obs_opt_ref')}</span>
      <code>lines=2</code><span>{t('obs_opt_lines')}</span>
    </div>
    <p class="ow-note" style="margin-top: 6px;">{t('obs_css_hint')}</p>
  </details>
</div>

<h4 class="ow-sec">{t('obs_files_title')}</h4>
<div class="ow-card">
  <label class="ow-row ow-row-click">
    <span class="ow-row-text">
      <span class="ow-row-title">{t('obs_files_enable')}</span>
      <span class="ow-row-hint">{enabled !== saved ? t('obs_files_saved_hint') : t('obs_files_hint')}</span>
    </span>
    <input class="ow-switch" type="checkbox" bind:checked={enabled} />
  </label>
  {#if status}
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
        <summary>current.txt, next.txt, title.txt, reference.txt, footer.txt</summary>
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
    margin: 6px 0 2px;
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 4px 12px;
    font-size: var(--text-xs);
    color: var(--text);
  }
  .obs-files code {
    display: inline;
    margin: 0;
    padding: 0;
    background: none;
    border: none;
    color: var(--accent-2);
  }
</style>
