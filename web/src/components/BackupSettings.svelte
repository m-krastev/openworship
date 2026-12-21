<script>
  // Settings > Backups: where the daily backups go, how many are kept, and how the last one
  // went. Everything here is saved right away and only from the computer running OpenWorship
  // (the server refuses it from anywhere else); other consoles see the status.
  import { onDestroy } from 'svelte';
  import { backupApi, failureText, formatSize, nameDate, timeOf } from '../lib/backups.js';
  import { tr } from '../lib/i18n.js';

  let { lang = 'en', onManage = () => {} } = $props();
  const t = (k) => tr(lang, k);

  const isLocal = ['127.0.0.1', 'localhost', '[::1]', '::1'].includes(location.hostname);
  let status = $state(null);
  let busy = $state(false);
  let err = $state('');
  let done = $state('');
  let copied = $state(false);
  let keep = $state(30);
  let timer = null;

  refresh();
  onDestroy(() => clearTimeout(timer));

  async function refresh() {
    clearTimeout(timer);
    try {
      status = await backupApi.status();
      keep = status.keep;
    } catch (e) {
      err = e.message;
    }
    // While a backup runs (the daily one may start any moment), follow it.
    if (status?.running) timer = setTimeout(refresh, 1500);
  }

  async function act(fn) {
    busy = true;
    err = '';
    done = '';
    try {
      const res = await fn();
      if (res?.status) status = res.status;
      else if (res && 'folder' in res) status = res;
      if (status) keep = status.keep;
      return res;
    } catch (e) {
      err = e.message;
    } finally {
      busy = false;
    }
  }

  const setOption = (opts) => act(() => backupApi.setOptions(opts));
  const folder = (action) => act(() => backupApi.folder(action));

  async function backUpNow() {
    const res = await act(() => backupApi.now());
    if (res?.name) done = t('bk_done').replace('{name}', res.name);
  }

  function saveKeep() {
    const n = Math.round(Number(keep));
    if (!n || n < 1 || n > 999) {
      keep = status?.keep ?? 30;
      return;
    }
    if (n !== status?.keep) setOption({ keep: n });
  }

  // navigator.clipboard needs a secure page (127.0.0.1 is; a phone on the LAN address isn't).
  async function copy(text) {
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
    copied = true;
    setTimeout(() => (copied = false), 1500);
  }

  function nextText(s) {
    if (s.next_due === 'off') return t('bk_next_off');
    if (s.next_due === 'tomorrow') return t('bk_next_tomorrow');
    if (s.next_due === 'retry') return t('bk_next_retry').replace('{time}', timeOf(s.retry_at));
    return t('bk_next_soon');
  }

  function resultText(r) {
    const time = timeOf(r.at);
    if (r.outcome === 'written')
      return t('bk_result_written').replace('{time}', time).replace('{size}', formatSize(r.size)).replace('{secs}', String(r.seconds ?? ''));
    if (r.outcome === 'unchanged') return t('bk_result_unchanged').replace('{time}', time);
    if (r.outcome === 'exists') return t('bk_result_exists').replace('{time}', time);
    return t('bk_result_failed').replace('{time}', time).replace('{msg}', failureText(t, r));
  }
</script>

{#if status}
  <h4>{t('settings_tab_backups')}</h4>
  <label class="field-check">
    <input type="checkbox" checked={status.auto} disabled={!isLocal || busy} onchange={(e) => setOption({ auto: e.currentTarget.checked })} />
    <span>{t('bk_auto')}</span>
  </label>
  <p class="hint">{t('bk_auto_hint')}</p>

  <h4>{t('bk_status_title')}</h4>
  <div class="bk-rows bk-status" data-testid="backup-status">
    <span>{t('bk_last')}</span>
    <span class="bk-val">
      {#if status.newest}
        {nameDate(status.newest.name)} · {formatSize(status.newest.size)} · {status.count === 1 ? t('bk_in_folder_one') : t('bk_in_folder').replace('{n}', status.count).replace('{size}', formatSize(status.total_size))}
      {:else}
        {t('bk_none_yet')}
      {/if}
    </span>
    <span></span>
    {#if status.last_result}
      <span>{t('bk_result')}</span>
      <span class="bk-val" class:bk-error={status.last_result.outcome === 'failed'}>{resultText(status.last_result)}</span>
      <span></span>
    {/if}
    <span>{t('bk_next')}</span>
    <span class="bk-val">{status.running ? t('bk_running') : nextText(status)}</span>
    <span></span>
  </div>
  {#if status.error}<p class="hint bk-error">{status.error}</p>{/if}
  {#if err}<p class="hint bk-error">{t('error_msg').replace('{msg}', err)}</p>{/if}
  {#if done}<p class="hint bk-ok">{done}</p>{/if}
  <div class="bk-actions">
    {#if isLocal}
      <button class="btn-sm primary" disabled={busy || !!status.running} onclick={backUpNow}>{busy ? t('bk_running') : t('bk_now')}</button>
    {/if}
    <button class="btn-sm" onclick={onManage}>{t('bk_manage')}</button>
  </div>
  <h4>{t('bk_folder_title')}</h4>
  <div class="bk-rows">
    <span>{t('bk_folder')}</span>
    <code class="bk-path" data-testid="backup-folder">{status.folder} {status.is_default ? t('bk_folder_default') : ''}</code>
    <button class="btn-sm" onclick={() => copy(status.folder)}>{copied ? t('bk_copied') : t('bk_copy')}</button>
  </div>
  {#if !status.folder_exists && !status.is_default}
    <p class="hint bk-error">{t('bk_folder_missing')}</p>
  {/if}
  {#if isLocal}
    <div class="bk-actions">
      <button class="btn-sm" disabled={busy} onclick={() => folder('pick')}>{t('bk_folder_choose')}</button>
      {#if !status.is_default}
        <button class="btn-sm" disabled={busy} onclick={() => folder('default')}>{t('bk_folder_reset')}</button>
      {/if}
      <button class="btn-sm" disabled={busy || (!status.folder_exists && !status.is_default)} onclick={() => act(() => backupApi.openFolder())}>{t('bk_open_folder')}</button>
    </div>
  {:else}
    <p class="hint">{t('bk_folder_local_only')}</p>
  {/if}
  <p class="hint">{t('bk_folder_hint')}</p>

  <h4>{t('bk_keep_title')}</h4>
  <div class="bk-keep">
    <span>{t('bk_keep')}</span>
    <input class="bk-num" type="number" min="1" max="999" bind:value={keep} disabled={!isLocal || busy} onchange={saveKeep} />
    <span>{t('bk_keep_unit')}</span>
  </div>
  <label class="field-check">
    <input type="checkbox" checked={status.keep_monthly} disabled={!isLocal || busy} onchange={(e) => setOption({ keep_monthly: e.currentTarget.checked })} />
    <span>{t('bk_keep_monthly')}</span>
  </label>
  <p class="hint">{t('bk_keep_hint')}</p>

  <h4>{t('bk_what_title')}</h4>
  <p class="hint">{t('bk_what_hint')}</p>
  <label class="field-check">
    <input type="checkbox" checked={status.theme_files} disabled={!isLocal || busy} onchange={(e) => setOption({ theme_files: e.currentTarget.checked })} />
    <span>{t('bk_theme_files').replace('{size}', formatSize(status.data_sizes?.theme_files))}</span>
  </label>
  <p class="hint">
    {t('bk_heavy_hint').replace('{bibles}', formatSize(status.data_sizes?.bibles)).replace('{audio}', formatSize(status.data_sizes?.song_audio))}
  </p>

  <p class="hint">{t('bk_saved_now')}</p>
{:else if err}
  <p class="hint bk-error">{t('error_msg').replace('{msg}', err)}</p>
{/if}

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
  .btn-sm:hover:not(:disabled) {
    background: #2d3852;
  }
  .btn-sm:disabled {
    opacity: 0.55;
  }
  .btn-sm.primary {
    background: #2563eb;
    border-color: #2563eb;
    color: #fff;
  }
  .bk-rows {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    gap: 6px 10px;
    align-items: center;
    font-size: 0.82rem;
    margin: 6px 0;
  }
  .bk-rows > span:first-child,
  .bk-status > span:nth-child(3n + 1) {
    color: #94a3b8;
  }
  .bk-path {
    white-space: normal;
    word-break: break-all;
    user-select: all;
  }
  .bk-val {
    color: #e2e8f0;
  }
  .bk-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin: 4px 0 8px;
  }
  .bk-keep {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 0.85rem;
    color: #e2e8f0;
  }
  .bk-num {
    width: 80px;
    background: #0b0e14;
    border: 1px solid #2b364d;
    border-radius: 5px;
    padding: 5px 8px;
    font-size: 0.84rem;
    color: #fff;
  }
  .bk-error {
    color: #fca5a5;
  }
  .bk-ok {
    color: #86efac;
  }
</style>
