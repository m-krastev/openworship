<script>
  import { untrack } from 'svelte';
  import { api } from '../lib/api.js';
  import { tr } from '../lib/i18n.js';
  import * as icons from '../lib/icons.js';
  import {
    aggregateUsage,
    buildUsageReportHtml,
    datePresetRange,
    formatUsageTime,
    toIsoDate
  } from '../lib/songUsage.js';
  import Button from '../lib/ui/Button.svelte';
  import Dialog from '../lib/ui/Dialog.svelte';
  import Field from '../lib/ui/Field.svelte';
  import Segmented from '../lib/ui/Segmented.svelte';

  // canDelete: OpenLP's usage records can only be deleted on the computer they are on.
  let { open = false, canDelete = false, settings = null, lang = 'en', onClose = () => {} } = $props();

  const t = (k) => tr(lang, k);

  let preset = $state('year');
  let from = $state('');
  let to = $state('');
  let viewMode = $state('summary'); // 'summary' | 'detailed'
  let records = $state([]);
  let loading = $state(false);
  let error = $state('');
  let statusMsg = $state('');

  // Prune old records workflow (dry-run preview -> explicit confirmation -> delete)
  let pruneOpen = $state(false);
  let pruneBefore = $state('');
  let prunePreview = $state(null); // { count, oldest_date, newest_date, before }
  let pruneBusy = $state(false);

  let summary = $derived(aggregateUsage(records));
  let churchCcli = $derived((settings?.ccli_number || '').trim());
  let csvUrl = $derived(api.usageExportCsvUrl(from, to));

  let presetItems = $derived([
    { value: '30d', label: t('usage_preset_30d') },
    { value: 'quarter', label: t('usage_preset_quarter') },
    { value: 'year', label: t('usage_preset_year') },
    { value: 'all', label: t('usage_preset_all') }
  ]);

  let viewItems = $derived([
    { value: 'summary', label: t('usage_view_summary') },
    { value: 'detailed', label: t('usage_view_detailed') }
  ]);

  function defaultPruneDate() {
    const d = new Date();
    d.setFullYear(d.getFullYear() - 1);
    return toIsoDate(d);
  }

  $effect(() => {
    if (open) {
      untrack(() => {
        const range = datePresetRange('year');
        preset = 'year';
        from = range.from;
        to = range.to;
        viewMode = 'summary';
        pruneOpen = false;
        pruneBefore = defaultPruneDate();
        prunePreview = null;
        statusMsg = '';
        error = '';
        load();
      });
    }
  });

  async function load() {
    loading = true;
    error = '';
    try {
      records = await api.listUsage(from, to);
    } catch (e) {
      error = e.message;
      records = [];
    } finally {
      loading = false;
    }
  }

  function applyPreset(p) {
    preset = p;
    const range = datePresetRange(p);
    from = range.from;
    to = range.to;
    load();
  }

  function onCustomDateChange() {
    preset = '';
    load();
  }

  function printReport() {
    const html = buildUsageReportHtml(records, summary, {
      from,
      to,
      mode: viewMode,
      churchCcli,
      lang,
      t
    });
    const iframe = document.createElement('iframe');
    iframe.style.position = 'fixed';
    iframe.style.right = '0';
    iframe.style.bottom = '0';
    iframe.style.width = '0';
    iframe.style.height = '0';
    iframe.style.border = '0';
    iframe.srcdoc = html;
    iframe.onload = () => {
      try {
        iframe.contentWindow?.focus();
        iframe.contentWindow?.print();
      } finally {
        setTimeout(() => iframe.remove(), 1500);
      }
    };
    document.body.appendChild(iframe);
  }

  async function checkPrune() {
    if (!pruneBefore) return;
    pruneBusy = true;
    error = '';
    statusMsg = '';
    prunePreview = null;
    try {
      const res = await api.previewDeleteUsage(pruneBefore);
      if (res.count === 0) {
        statusMsg = t('usage_delete_none').replace('{date}', pruneBefore);
      } else {
        prunePreview = { ...res, before: pruneBefore };
      }
    } catch (e) {
      error = e.message;
    } finally {
      pruneBusy = false;
    }
  }

  async function confirmPrune() {
    if (!prunePreview) return;
    pruneBusy = true;
    error = '';
    try {
      const res = await api.deleteUsageBefore(prunePreview.before);
      statusMsg = t('usage_deleted_done').replace('{count}', String(res.deleted ?? prunePreview.count));
      prunePreview = null;
      pruneOpen = false;
      await load();
    } catch (e) {
      error = e.message;
    } finally {
      pruneBusy = false;
    }
  }
</script>

{#if open}
  <Dialog
    open
    flush
    class="su-dialog"
    title={t('usage_report_title')}
    width="940px"
    height="700px"
    closeLabel={t('close')}
    {onClose}
  >
    <div class="su-controls">
      <div class="su-row">
        <Segmented value={preset} items={presetItems} size="sm" onValueChange={applyPreset} />
        <div class="su-dates">
          <Field
            type="date"
            size="sm"
            label={t('usage_from')}
            bind:value={from}
            oninput={onCustomDateChange}
            class="su-date-field"
          />
          <Field
            type="date"
            size="sm"
            label={t('usage_to')}
            bind:value={to}
            oninput={onCustomDateChange}
            class="su-date-field"
          />
        </div>
        <div class="su-spacer"></div>
        <Segmented bind:value={viewMode} items={viewItems} size="sm" />
      </div>

      <div class="su-meta-bar">
        <div class="su-meta-item">
          <span class="su-meta-label">{t('usage_ccli_licence')}:</span>
          <strong class:muted={!churchCcli}>{churchCcli || t('usage_ccli_not_set')}</strong>
        </div>
        <div class="su-meta-stats">
          <span>{t('usage_total_plays').replace('{n}', String(records.length))}</span>
          <span>·</span>
          <span>{t('usage_unique_songs').replace('{n}', String(summary.length))}</span>
        </div>
      </div>

      {#if pruneOpen}
        <div class="su-prune-box">
          <div class="su-prune-row">
            <label class="su-prune-label">
              <span>{t('usage_delete_before_label')}</span>
              <input
                type="date"
                class="su-input"
                bind:value={pruneBefore}
                oninput={() => (prunePreview = null)}
              />
            </label>
            <Button variant="secondary" size="sm" disabled={pruneBusy || !pruneBefore} onclick={checkPrune}>
              {t('usage_delete_check')}
            </Button>
            <Button variant="ghost" size="sm" onclick={() => { pruneOpen = false; prunePreview = null; }}>
              {t('cancel')}
            </Button>
          </div>

          {#if prunePreview}
            <div class="su-prune-confirm" role="alert">
              <div class="su-prune-confirm-title">{t('usage_delete_confirm_title')}</div>
              <p class="su-prune-confirm-body">
                {t('usage_delete_confirm_body')
                  .replace('{count}', String(prunePreview.count))
                  .replace('{from}', prunePreview.oldest_date || '—')
                  .replace('{to}', prunePreview.newest_date || '—')
                  .replace('{before}', prunePreview.before)}
              </p>
              <div class="su-prune-confirm-actions">
                <Button variant="danger" size="sm" disabled={pruneBusy} onclick={confirmPrune}>
                  {t('usage_delete_confirm_go').replace('{count}', String(prunePreview.count))}
                </Button>
                <Button variant="secondary" size="sm" disabled={pruneBusy} onclick={() => (prunePreview = null)}>
                  {t('cancel')}
                </Button>
              </div>
            </div>
          {/if}
        </div>
      {/if}
    </div>

    <div class="su-body">
      {#if loading}
        <div class="su-empty">{t('usage_loading')}</div>
      {:else if records.length === 0}
        <div class="su-empty">{t('usage_empty')}</div>
      {:else if viewMode === 'summary'}
        <table class="su-table">
          <thead>
            <tr>
              <th>{t('usage_col_title')}</th>
              <th>{t('usage_col_authors')}</th>
              <th>{t('usage_col_ccli')}</th>
              <th class="num">{t('usage_col_plays')}</th>
              <th>{t('usage_col_last_used')}</th>
            </tr>
          </thead>
          <tbody>
            {#each summary as row}
              <tr>
                <td class="title-col">{row.title}</td>
                <td class="muted-col">{row.authors}</td>
                <td class="mono">{row.ccl_number || '—'}</td>
                <td class="num"><strong>{row.count}</strong></td>
                <td class="nowrap muted-col">{row.last_date}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      {:else}
        <table class="su-table">
          <thead>
            <tr>
              <th>{t('usage_col_date')}</th>
              <th>{t('usage_col_time')}</th>
              <th>{t('usage_col_title')}</th>
              <th>{t('usage_col_authors')}</th>
              <th>{t('usage_col_ccli')}</th>
              <th>{t('usage_col_source')}</th>
            </tr>
          </thead>
          <tbody>
            {#each records as rec (rec.id)}
              <tr>
                <td class="nowrap">{rec.usage_date}</td>
                <td class="nowrap muted-col">{formatUsageTime(rec.usage_time)}</td>
                <td class="title-col">{rec.title}</td>
                <td class="muted-col">{rec.authors}</td>
                <td class="mono">{rec.ccl_number || '—'}</td>
                <td class="nowrap muted-col">
                  {(rec.source || '').toLowerCase() === 'printed'
                    ? t('usage_source_printed')
                    : t('usage_source_display')}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      {/if}
    </div>

    {#snippet footer()}
      <div class="su-footer-left">
        {#if canDelete}<Button
          variant="danger"
          size="sm"
          icon={icons.mdiDeleteOutline}
          onclick={() => {
            pruneOpen = !pruneOpen;
            prunePreview = null;
          }}
        >
          {t('usage_delete_before_btn')}
        </Button>{/if}
        {#if error}
          <span class="su-err">{error}</span>
        {:else if statusMsg}
          <span class="su-ok">{statusMsg}</span>
        {/if}
      </div>
      <div class="su-footer-right">
        <a class="su-csv-link" href={csvUrl} download="songusage.csv">
          <Button variant="secondary" size="sm" icon={icons.mdiExport}>{t('usage_export_csv')}</Button>
        </a>
        <Button variant="secondary" size="sm" icon={icons.mdiPrinterOutline} onclick={printReport}>
          {t('usage_print_report')}
        </Button>
        <Button variant="primary" size="sm" onclick={onClose}>{t('close')}</Button>
      </div>
    {/snippet}
  </Dialog>
{/if}

<style>
  .su-controls {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding: var(--sp-3) var(--sp-4);
    border-bottom: 1px solid var(--line);
    background: var(--bg);
  }
  .su-row {
    display: flex;
    align-items: flex-end;
    gap: var(--sp-2);
    flex-wrap: wrap;
  }
  .su-dates {
    display: flex;
    align-items: flex-end;
    gap: var(--sp-2);
  }
  .su-dates :global(.su-date-field) {
    width: 148px;
  }
  .su-spacer {
    flex: 1;
  }
  .su-meta-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--sp-2);
    font-size: var(--text-md);
    color: var(--text-2);
  }
  .su-meta-item {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }
  .su-meta-item strong {
    color: var(--text-1);
  }
  .su-meta-item strong.muted {
    color: var(--text-3);
    font-weight: 400;
  }
  .su-meta-stats {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    color: var(--text-1);
    font-weight: 400;
  }
  .su-prune-box {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding: var(--sp-2) var(--sp-3);
    background: var(--surface-2);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
  }
  .su-prune-row {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    flex-wrap: wrap;
  }
  .su-prune-label {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-md);
    color: var(--text-1);
  }
  .su-input {
    background: var(--bg);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    padding: var(--sp-1) var(--sp-2);
    color: var(--text-1);
    font-size: var(--text-md);
  }
  .su-prune-confirm {
    padding: var(--sp-2) var(--sp-3);
    background: var(--live-tint);
    border: 1px solid var(--live-line);
    border-radius: var(--r-sm);
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .su-prune-confirm-title {
    font-weight: 600;
    font-size: var(--text-md);
    color: var(--live-text);
  }
  .su-prune-confirm-body {
    margin: 0;
    font-size: var(--text-md);
    color: var(--text-1);
    line-height: var(--lh-md);
  }
  .su-prune-confirm-actions {
    display: flex;
    gap: var(--sp-2);
  }
  .su-body {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 0 var(--sp-4) var(--sp-3);
  }
  .su-empty {
    padding: var(--sp-12) var(--sp-4);
    text-align: center;
    color: var(--text-2);
    font-size: var(--text-md);
  }
  .su-table {
    width: 100%;
    border-collapse: collapse;
    font-size: var(--text-md);
  }
  .su-table thead th {
    position: sticky;
    top: 0;
    background: var(--surface-1);
    text-align: left;
    padding: var(--sp-2) var(--sp-2) var(--sp-2);
    border-bottom: 1px solid var(--line-strong);
    font-size: var(--text-xs);
    color: var(--text-2);
  }
  .su-table tbody td {
    padding: var(--sp-2) var(--sp-2);
    border-bottom: 1px solid var(--line);
    color: var(--text-1);
    vertical-align: top;
  }
  .su-table tbody tr:hover td {
    background: var(--surface-2);
  }
  .su-table .num {
    text-align: right;
    white-space: nowrap;
  }
  .su-table .nowrap {
    white-space: nowrap;
  }
  .su-table .title-col {
    font-weight: 400;
  }
  .su-table .muted-col {
    color: var(--text-2);
  }
  .su-table .mono {
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    color: var(--text-2);
    white-space: nowrap;
  }
  .su-footer-left {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    margin-right: auto;
    min-width: 0;
  }
  .su-footer-right {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }
  .su-csv-link {
    text-decoration: none;
  }
  .su-err {
    font-size: var(--text-md);
    color: var(--live-text);
  }
  .su-ok {
    font-size: var(--text-md);
    color: var(--ok-text);
  }
</style>
