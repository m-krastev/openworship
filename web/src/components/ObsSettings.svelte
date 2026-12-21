<script>
  // Settings > OBS: the browser-source address, and the text files for OBS text sources
  // (on/off is part of the settings draft; the folder is changed right away, and only from
  // the computer running OpenWorship: the server refuses it from anywhere else).
  import { api } from '../lib/api.js';
  import { tr } from '../lib/i18n.js';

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

<h4>{t('obs_browser_title')}</h4>
<p class="hint">{t('obs_browser_hint')}</p>
<div class="obs-rows">
  <span>{t('obs_url_this_pc')}</span>
  <code>{localUrl}</code>
  <button class="btn-sm" onclick={() => copy(localUrl, 'local')}>{copied === 'local' ? t('obs_copied') : t('obs_copy')}</button>
  {#if lanUrl && lanUrl !== localUrl}
    <span>{t('obs_url_other_pc')}</span>
    <code>{lanUrl}</code>
    <button class="btn-sm" onclick={() => copy(lanUrl, 'lan')}>{copied === 'lan' ? t('obs_copied') : t('obs_copy')}</button>
  {/if}
</div>
<p class="hint">{t('obs_options_hint')}</p>
<div class="obs-files">
  <code>box=1</code><span>{t('obs_opt_box')}</span>
  <code>pos=top</code><span>{t('obs_opt_pos')} <code>pos=middle</code></span>
  <code>align=left</code><span>{t('obs_opt_align')} <code>align=right</code></span>
  <code>size=6</code><span>{t('obs_opt_size')}</span>
  <code>ref=0</code><span>{t('obs_opt_ref')}</span>
  <code>lines=2</code><span>{t('obs_opt_lines')}</span>
</div>
<p class="hint">{t('obs_css_hint')}</p>

<h4>{t('obs_files_title')}</h4>
<label class="field-check">
  <input type="checkbox" bind:checked={enabled} />
  <span>{t('obs_files_enable')}</span>
</label>
{#if enabled !== saved}
  <p class="hint">{t('obs_files_saved_hint')}</p>
{/if}
{#if status}
  <div class="obs-rows">
    <span>{t('obs_folder')}</span>
    <code class="obs-path">{status.folder} {status.is_default ? t('obs_folder_default') : ''}</code>
    <button class="btn-sm" onclick={() => copy(status.folder, 'folder')}>{copied === 'folder' ? t('obs_copied') : t('obs_copy')}</button>
  </div>
  {#if isLocal}
    <div class="obs-actions">
      <button class="btn-sm" disabled={busy} onclick={() => folder('pick')}>{t('obs_folder_choose')}</button>
      {#if !status.is_default}
        <button class="btn-sm" disabled={busy} onclick={() => folder('default')}>{t('obs_folder_reset')}</button>
      {/if}
    </div>
  {:else}
    <p class="hint">{t('obs_folder_local_only')}</p>
  {/if}
  {#if err || status.error}
    <p class="hint obs-error">{t('obs_write_error').replace('{msg}', err || status.error)}</p>
  {/if}
{/if}
<p class="hint">{t('obs_files_hint')}</p>
<div class="obs-files">
  <code>current.txt</code><span>{t('obs_file_current')}</span>
  <code>next.txt</code><span>{t('obs_file_next')}</span>
  <code>title.txt</code><span>{t('obs_file_title')}</span>
  <code>reference.txt</code><span>{t('obs_file_reference')}</span>
  <code>footer.txt</code><span>{t('obs_file_footer')}</span>
</div>

<style>
  /* The settings dialog's look (its styles are scoped to its own markup). */
  h4 {
    margin: 8px 0 2px;
    font-size: 0.86rem;
    color: #cbd5e1;
    border-bottom: 1px solid #232c40;
    padding-bottom: 4px;
  }
  h4:first-child {
    margin-top: 0;
  }
  .hint {
    font-size: 0.82rem;
    color: #94a3b8;
    margin: 0;
  }
  .field-check {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 0.85rem;
    color: #e2e8f0;
  }
  .btn-sm {
    background: #232c40;
    border: 1px solid #334155;
    border-radius: 5px;
    padding: 5px 12px;
    font-size: 0.82rem;
    font-weight: 600;
    color: #e2e8f0;
    white-space: nowrap;
  }
  .btn-sm:hover {
    background: #2d3852;
  }

  .obs-rows {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    gap: 6px 10px;
    align-items: center;
    font-size: 0.82rem;
    margin: 6px 0;
  }
  .obs-rows span {
    color: #94a3b8;
  }
  .obs-rows code {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    user-select: all;
  }
  .obs-rows code.obs-path {
    white-space: normal;
    word-break: break-all;
  }
  .obs-actions {
    display: flex;
    gap: 8px;
    margin: 4px 0 8px;
  }
  .obs-files {
    margin: 4px 0 8px;
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 4px 12px;
    font-size: 0.8rem;
    color: #cbd5e1;
  }
  .obs-error {
    color: #fca5a5;
  }
</style>
