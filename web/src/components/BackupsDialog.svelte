<script>
  // Tools > Backups…: the backups in the backup folder (date, size, what is in them) and
  // restoring chosen parts of one, after a clear confirmation. The server makes a safety backup
  // of the current data first. Only on the computer running OpenWorship.
  import { availableGroups, backupApi, contentsOf, defaultGroups, formatSize, nameDate } from '../lib/backups.js';
  import { tr } from '../lib/i18n.js';

  let { open = false, lang = 'en', onClose = () => {}, onRestored = () => {}, onSettings = () => {} } = $props();
  const t = (k) => tr(lang, k);
  const isLocal = ['127.0.0.1', 'localhost', '[::1]', '::1'].includes(location.hostname);

  let data = $state(null);
  let loading = $state(false);
  let err = $state('');
  let target = $state(null); // the backup being restored from
  let groups = $state([]);
  let restoring = $state(false);
  let result = $state(null);

  $effect(() => {
    if (open) {
      target = null;
      result = null;
      if (isLocal) load();
    }
  });

  async function load() {
    loading = true;
    err = '';
    try {
      data = await backupApi.list();
    } catch (e) {
      err = e.message;
      data = null;
    } finally {
      loading = false;
    }
  }

  function startRestore(b) {
    target = b;
    groups = defaultGroups(b.parts);
    result = null;
    err = '';
  }

  function toggle(g, on) {
    groups = on ? [...new Set([...groups, g])] : groups.filter((x) => x !== g);
  }

  async function doRestore() {
    restoring = true;
    err = '';
    try {
      result = await backupApi.restore(target.name, groups);
      target = null;
      onRestored(result);
      await load();
    } catch (e) {
      err = e.message;
    } finally {
      restoring = false;
    }
  }

  function contentsText(parts) {
    return contentsOf(parts)
      .map((c) => {
        let s = c.n != null ? t(c.key).replace('{n}', c.n) : t(c.key);
        if (c.heldIn) s += ` (${t('bk_held_in').replace('{date}', c.heldIn)})`;
        return s;
      })
      .join(' · ');
  }

  function close() {
    if (!restoring) onClose();
  }
</script>

{#if open}
  <div class="bk-backdrop">
    <div class="bk-window" role="dialog" aria-modal="true" aria-label={t('bk_dialog_title')}>
      <header class="bk-header">
        <strong>{t('bk_dialog_title')}</strong>
        <button class="bk-close" onclick={close} aria-label={t('close')}>×</button>
      </header>
      <div class="bk-body">
        {#if !isLocal}
          <p class="bk-note">{t('bk_local_only')}</p>
        {:else if target}
          <h4>{t('bk_restore_title').replace('{date}', nameDate(target.name))}</h4>
          {#if data?.openlp_running}
            <p class="bk-warn" role="alert">{t('bk_openlp_running')}</p>
          {:else}
            <p class="bk-note">{t('bk_openlp_close')}</p>
          {/if}
          <p>{t('bk_restore_what')}</p>
          <div class="bk-groups">
            {#each availableGroups(target.parts) as g}
              <label>
                <input type="checkbox" checked={groups.includes(g)} onchange={(e) => toggle(g, e.currentTarget.checked)} data-group={g} />
                <span>{t('bk_g_' + g)}</span>
              </label>
            {/each}
          </div>
          <p class="bk-warn-soft">{t('bk_restore_warn').replace('{date}', nameDate(target.name))}</p>
        {:else}
          {#if result}
            <div class="bk-result" role="status">
              <p>{t('bk_restored').replace('{name}', result.safety_backup)}</p>
              {#if result.notes?.includes('bibles_restart')}<p>{t('bk_restore_bibles_note')}</p>{/if}
              {#each result.warnings || [] as w}
                <p class="bk-note">{t('bk_warn_' + w.reason).replace('{what}', t('bk_part_' + w.part)).replace('{date}', nameDate(w.holder) || w.holder)}</p>
              {/each}
              {#if result.errors?.length}
                <p class="bk-error">{t('bk_restore_errors')}</p>
                <ul>{#each result.errors as e}<li>{e}</li>{/each}</ul>
              {/if}
            </div>
          {/if}
          {#if data}
            <p class="bk-note bk-folder">{t('bk_folder')}: <code>{data.folder}</code></p>
            {#if data.backups.length === 0}
              <p class="bk-note">{t('bk_list_empty')}</p>
            {:else}
              <div class="bk-table" role="table">
                <div class="bk-tr bk-th" role="row">
                  <span>{t('bk_col_date')}</span><span>{t('bk_col_size')}</span><span>{t('bk_col_contents')}</span><span></span>
                </div>
                {#each data.backups as b (b.name)}
                  <div class="bk-tr" role="row" data-backup={b.name}>
                    <span class="bk-date">
                      {nameDate(b.name)}
                      {#if b.reason}<small>{t('bk_reason_' + b.reason)}</small>{/if}
                    </span>
                    <span>{formatSize(b.size)}</span>
                    <span class="bk-contents">
                      {#if b.error}<span class="bk-error">{t('bk_unreadable').replace('{msg}', b.error)}</span>{:else}{contentsText(b.parts)}{/if}
                    </span>
                    <span>
                      {#if !b.error}<button class="btn-sm" onclick={() => startRestore(b)}>{t('bk_restore')}</button>{/if}
                    </span>
                  </div>
                {/each}
              </div>
            {/if}
          {:else if loading}
            <p class="bk-note">…</p>
          {/if}
        {/if}
        {#if err}<p class="bk-error">{t('error_msg').replace('{msg}', err)}</p>{/if}
      </div>
      <footer class="bk-footer">
        {#if target}
          <button class="btn-sm" disabled={restoring} onclick={() => (target = null)}>{t('cancel')}</button>
          <button class="btn-sm danger" disabled={restoring || groups.length === 0} onclick={doRestore}>
            {restoring ? t('bk_restoring') : t('bk_restore_confirm')}
          </button>
        {:else}
          <button class="btn-sm" onclick={() => { onClose(); onSettings(); }}>{t('bk_notice_settings')}</button>
          <span class="bk-spacer"></span>
          {#if isLocal}<button class="btn-sm" disabled={loading} onclick={load}>{t('bk_refresh')}</button>{/if}
          <button class="btn-sm primary" onclick={close}>{t('close')}</button>
        {/if}
      </footer>
    </div>
  </div>
{/if}

<style>
  .bk-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.72);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 85;
    padding: 16px;
  }
  .bk-window {
    width: min(880px, 100%);
    max-height: 90vh;
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-md);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .bk-header,
  .bk-footer {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 14px;
    background: var(--surface-2);
  }
  .bk-header {
    justify-content: space-between;
    border-bottom: 1px solid var(--line-strong);
  }
  .bk-footer {
    border-top: 1px solid var(--line-strong);
    justify-content: flex-end;
  }
  .bk-spacer {
    flex: 1;
  }
  .bk-close {
    background: transparent;
    border: none;
    color: var(--text-2);
    font-size: 1.2rem;
  }
  .bk-body {
    flex: 1;
    overflow-y: auto;
    padding: 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-height: 0;
    color: var(--text-1);
    font-size: var(--text-md);
    line-height: 1.45;
  }
  .bk-body p,
  .bk-body h4 {
    margin: 0;
  }
  h4 {
    font-size: var(--text-md);
  }
  .bk-note {
    color: var(--text-2);
    font-size: var(--text-sm);
  }
  .bk-folder code {
    word-break: break-all;
  }
  .bk-error {
    color: #f87171;
  }
  .bk-warn {
    color: #fde68a;
    background: var(--warn-tint);
    border: 1px solid var(--warn-line);
    border-radius: var(--r-sm);
    padding: 8px 10px;
  }
  .bk-warn-soft {
    color: #fde68a;
  }
  .bk-result {
    background: var(--ok-tint);
    border: 1px solid var(--ok-line);
    border-radius: var(--r-sm);
    padding: 8px 10px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .bk-result ul {
    margin: 0;
    padding-left: 18px;
  }
  .bk-groups {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .bk-groups label {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  .bk-table {
    display: flex;
    flex-direction: column;
    border: 1px solid var(--line);
    border-radius: var(--r-sm);
    overflow: hidden;
  }
  .bk-tr {
    display: grid;
    grid-template-columns: 170px 80px minmax(0, 1fr) auto;
    gap: 10px;
    align-items: center;
    padding: 6px 10px;
    border-top: 1px solid var(--line);
  }
  .bk-tr:first-child {
    border-top: none;
  }
  .bk-th {
    background: var(--bg);
    color: var(--text-2);
    font-size: var(--text-xs);
    font-weight: 600;
  }
  .bk-date {
    display: flex;
    flex-direction: column;
  }
  .bk-date small {
    color: var(--text-2);
    font-size: var(--text-xs);
  }
  .bk-contents {
    font-size: var(--text-sm);
    color: var(--text-1);
  }
  .btn-sm {
    background: var(--surface-2);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    padding: 5px 12px;
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--text-1);
    white-space: nowrap;
  }
  .btn-sm:hover:not(:disabled) {
    background: var(--surface-3);
  }
  .btn-sm:disabled {
    opacity: 0.55;
  }
  .btn-sm.primary {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--on-accent);
  }
  .btn-sm.danger {
    background: var(--live);
    border-color: var(--live);
    color: #fff;
  }
</style>
