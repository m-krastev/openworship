<script>
  // Settings > Backups: where the daily backups go, how many are kept, and how the last one
  // went. Everything here is saved right away and only from the computer running OpenWorship
  // (the server refuses it from anywhere else); other consoles see the status.
  import { onDestroy } from 'svelte';
  import { backupApi, failureText, formatSize, nameDate, timeOf } from '../lib/backups.js';
  import { tr } from '../lib/i18n.js';
  import Button from '../lib/ui/Button.svelte';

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
  <h4 class="ow-sec">{t('settings_tab_backups')}</h4>
  <div class="ow-card">
    <label class="ow-row ow-row-click">
      <span class="ow-row-text">
        <span class="ow-row-title">{t('bk_auto')}</span>
        <span class="ow-row-hint">{t('bk_auto_hint')}</span>
      </span>
      <input
        class="ow-switch"
        type="checkbox"
        checked={status.auto}
        disabled={!isLocal || busy}
        onchange={(e) => setOption({ auto: e.currentTarget.checked })}
      />
    </label>
    <div class="ow-row ow-stack" data-testid="backup-status">
      <div class="ow-kv bk-kv">
        <span class="ow-kv-label">{t('bk_last')}</span>
        <span class="ow-kv-val">
          {#if status.newest}
            {nameDate(status.newest.name)} · {formatSize(status.newest.size)} · {status.count === 1 ? t('bk_in_folder_one') : t('bk_in_folder').replace('{n}', status.count).replace('{size}', formatSize(status.total_size))}
          {:else}
            {t('bk_none_yet')}
          {/if}
        </span>
        <span></span>
        {#if status.last_result}
          <span class="ow-kv-label">{t('bk_result')}</span>
          <span class="ow-kv-val" class:bk-err-text={status.last_result.outcome === 'failed'}>{resultText(status.last_result)}</span>
          <span></span>
        {/if}
        <span class="ow-kv-label">{t('bk_next')}</span>
        <span class="ow-kv-val">{status.running ? t('bk_running') : nextText(status)}</span>
        <span></span>
      </div>
      <div class="ow-actions">
        {#if isLocal}
          <Button variant="primary" size="sm" class="primary" disabled={busy || !!status.running} onclick={backUpNow}>{busy ? t('bk_running') : t('bk_now')}</Button>
        {/if}
        <Button variant="secondary" size="sm" onclick={onManage}>{t('bk_manage')}</Button>
      </div>
    </div>
  </div>
  {#if status.error}<p class="ow-banner err">{status.error}</p>{/if}
  {#if err}<p class="ow-banner err">{t('error_msg').replace('{msg}', err)}</p>{/if}
  {#if done}<p class="ow-banner ok">{done}</p>{/if}

  <h4 class="ow-sec">{t('bk_folder_title')}</h4>
  <div class="ow-card ow-card-pad bk-stack">
    <div class="ow-kv">
      <span class="ow-kv-label">{t('bk_folder')}</span>
      <code class="ow-kv-code wrap" data-testid="backup-folder">{status.folder} {status.is_default ? t('bk_folder_default') : ''}</code>
      <Button variant="secondary" size="sm" onclick={() => copy(status.folder)}>{copied ? t('bk_copied') : t('bk_copy')}</Button>
    </div>
    {#if !status.folder_exists && !status.is_default}
      <p class="ow-banner err">{t('bk_folder_missing')}</p>
    {/if}
    {#if isLocal}
      <div class="ow-actions">
        <Button variant="secondary" size="sm" disabled={busy} onclick={() => folder('pick')}>{t('bk_folder_choose')}</Button>
        {#if !status.is_default}
          <Button variant="secondary" size="sm" disabled={busy} onclick={() => folder('default')}>{t('bk_folder_reset')}</Button>
        {/if}
        <Button variant="secondary" size="sm" disabled={busy || (!status.folder_exists && !status.is_default)} onclick={() => act(() => backupApi.openFolder())}>{t('bk_open_folder')}</Button>
      </div>
    {:else}
      <p class="ow-note">{t('bk_folder_local_only')}</p>
    {/if}
    <p class="ow-note">{t('bk_folder_hint')}</p>
  </div>

  <h4 class="ow-sec">{t('bk_keep_title')}</h4>
  <div class="ow-card">
    <div class="ow-row">
      <div class="ow-row-text">
        <span class="ow-row-title">{t('bk_keep')}</span>
        <span class="ow-row-hint">{t('bk_keep_hint')}</span>
      </div>
      <div class="bk-keep">
        <input class="ow-input bk-num" type="number" min="1" max="999" bind:value={keep} disabled={!isLocal || busy} onchange={saveKeep} />
        <span class="bk-unit">{t('bk_keep_unit')}</span>
      </div>
    </div>
    <label class="ow-row ow-row-click">
      <span class="ow-row-text">
        <span class="ow-row-title">{t('bk_keep_monthly')}</span>
      </span>
      <input
        class="ow-switch"
        type="checkbox"
        checked={status.keep_monthly}
        disabled={!isLocal || busy}
        onchange={(e) => setOption({ keep_monthly: e.currentTarget.checked })}
      />
    </label>
  </div>

  <h4 class="ow-sec">{t('bk_what_title')}</h4>
  <div class="ow-card">
    <label class="ow-row ow-row-click">
      <span class="ow-row-text">
        <span class="ow-row-title">{t('bk_theme_files').replace('{size}', formatSize(status.data_sizes?.theme_files))}</span>
        <span class="ow-row-hint">{t('bk_what_hint')}</span>
      </span>
      <input
        class="ow-switch"
        type="checkbox"
        checked={status.theme_files}
        disabled={!isLocal || busy}
        onchange={(e) => setOption({ theme_files: e.currentTarget.checked })}
      />
    </label>
  </div>
  <p class="ow-note">
    {t('bk_heavy_hint').replace('{bibles}', formatSize(status.data_sizes?.bibles)).replace('{audio}', formatSize(status.data_sizes?.song_audio))}
  </p>
{:else if err}
  <p class="ow-banner err">{t('error_msg').replace('{msg}', err)}</p>
{/if}

<style>
  .bk-kv {
    width: 100%;
  }
  .bk-stack {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .bk-keep {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }
  .bk-num {
    width: 76px;
  }
  .bk-unit {
    font-size: var(--text-sm);
    color: var(--muted);
    white-space: nowrap;
  }
  .bk-err-text {
    color: #fca5a5;
  }
</style>
