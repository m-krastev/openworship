<script>
  // File > Import > Bible… (and Bibles tab empty state): import a Bible file or add a Web Bible.
  import { api } from '../lib/api.js';
  import { tr } from '../lib/i18n.js';
  import Button from '../lib/ui/Button.svelte';
  import Dialog from '../lib/ui/Dialog.svelte';
  import Field from '../lib/ui/Field.svelte';
  import Segmented from '../lib/ui/Segmented.svelte';

  let {
    open = false,
    lang = 'en',
    onClose = () => {},
    onImported = () => {}
  } = $props();

  const t = (k) => tr(lang, k);

  const FORMATS = [
    'auto',
    'open_lp_sqlite',
    'osis',
    'zefania',
    'open_song',
    'csv'
  ];

  const WEB_SOURCES = ['BibleGateway', 'BibleServer', 'Crosswalk'];

  const WEB_PRESETS = [
    { label: 'BG1940', name: 'Български 1940 (BG1940)', source: 'BibleGateway', code: 'BG1940' },
    { label: 'BPB', name: 'Български превод (BPB)', source: 'BibleGateway', code: 'BPB' },
    { label: 'ESV', name: 'English Standard Version (ESV)', source: 'BibleGateway', code: 'ESV' },
    { label: 'NIV', name: 'New International Version (NIV)', source: 'BibleGateway', code: 'NIV' },
    { label: 'KJV', name: 'King James Version (KJV)', source: 'BibleGateway', code: 'KJV' },
    { label: 'LUT', name: 'Lutherbibel 2017 (LUT)', source: 'BibleServer', code: 'LUT' }
  ];

  let mode = $state('file'); // 'file' | 'web'
  let format = $state('auto');
  let file = $state(null);
  let customName = $state('');
  let dragOver = $state(false);
  let fileInput = $state(null);

  let webSource = $state('BibleGateway');
  let webCode = $state('');
  let webName = $state('');

  let busy = $state(false);
  let error = $state('');
  let success = $state('');

  let modeItems = $derived([
    { value: 'file', label: t('bible_import_mode_file') },
    { value: 'web', label: t('bible_import_mode_web') }
  ]);

  $effect(() => {
    if (open) reset();
  });

  function reset() {
    format = 'auto';
    file = null;
    customName = '';
    dragOver = false;
    webSource = 'BibleGateway';
    webCode = '';
    webName = '';
    busy = false;
    error = '';
    success = '';
  }

  function close() {
    if (busy) return;
    onClose();
  }

  function onFilePicked(e) {
    const picked = e.target.files?.[0] || null;
    if (picked) {
      file = picked;
      error = '';
      success = '';
    }
    e.target.value = '';
  }

  function onDrop(e) {
    e.preventDefault();
    dragOver = false;
    const dropped = e.dataTransfer?.files?.[0] || null;
    if (dropped) {
      file = dropped;
      error = '';
      success = '';
    }
  }

  function applyPreset(p) {
    webSource = p.source;
    webCode = p.code;
    webName = p.name;
    error = '';
    success = '';
  }

  async function submitFile() {
    if (!file) {
      error = t('bible_import_need_file');
      return;
    }
    busy = true;
    error = '';
    success = '';
    try {
      const info = await api.importBibleFile(file, format, customName);
      success = t('bible_import_done')
        .replace('{name}', info.name)
        .replace('{books}', String(info.book_count))
        .replace('{verses}', String(info.verse_count));
      file = null;
      customName = '';
      onImported(info);
    } catch (e) {
      error = e.message || String(e);
    } finally {
      busy = false;
    }
  }

  async function submitWeb() {
    if (!webName.trim() || !webCode.trim()) {
      error = t('bible_import_need_web_fields');
      return;
    }
    busy = true;
    error = '';
    success = '';
    try {
      const info = await api.createWebBible(webName.trim(), webSource, webCode.trim());
      success = t('bible_import_web_done')
        .replace('{name}', info.name)
        .replace('{source}', info.download_source || webSource);
      webCode = '';
      webName = '';
      onImported(info);
    } catch (e) {
      error = e.message || String(e);
    } finally {
      busy = false;
    }
  }
</script>

{#if open}
  <Dialog
    open
    title={t('bible_import_title')}
    width="560px"
    closeLabel={t('close')}
    closeDisabled={busy}
    onClose={close}
  >
    <Segmented
      bind:value={mode}
      items={modeItems}
      size="md"
      fullWidth
      ariaLabel={t('bible_import_title')}
      onValueChange={() => {
        error = '';
        success = '';
      }}
    />

    {#if mode === 'file'}
      <p class="bi-hint">{t('bible_import_file_hint')}</p>

      <div
        class="bi-drop"
        class:over={dragOver}
        role="button"
        tabindex="0"
        onclick={() => !busy && fileInput?.click()}
        onkeydown={(e) => {
          if ((e.key === 'Enter' || e.key === ' ') && !busy) {
            e.preventDefault();
            fileInput?.click();
          }
        }}
        ondragover={(e) => {
          e.preventDefault();
          dragOver = true;
        }}
        ondragleave={() => (dragOver = false)}
        ondrop={onDrop}
      >
        {#if file}
          <div class="bi-file-name">{file.name}</div>
          <div class="bi-file-size">{(file.size / 1024).toFixed(1)} KB</div>
        {:else}
          <div class="bi-drop-text">{t('bible_import_drop_hint')}</div>
        {/if}
        <Button
          variant="secondary"
          size="sm"
          onclick={(e) => {
            e.stopPropagation();
            fileInput?.click();
          }}
          disabled={busy}
        >
          {t('bible_import_choose_file')}
        </Button>
        <input
          bind:this={fileInput}
          type="file"
          accept=".sqlite,.db,.xml,.xmm,.csv"
          onchange={onFilePicked}
          hidden
        />
      </div>

      <label class="bi-select-row">
        <span>{t('bible_import_format')}</span>
        <select class="bi-select" bind:value={format} disabled={busy}>
          {#each FORMATS as f}
            <option value={f}>{t(`bible_fmt_${f}`)}</option>
          {/each}
        </select>
      </label>

      <Field
        label={t('bible_import_custom_name')}
        placeholder={t('bible_import_custom_name_ph')}
        bind:value={customName}
        disabled={busy}
      />
    {:else}
      <p class="bi-hint">{t('bible_import_web_hint')}</p>

      <div class="bi-presets">
        <span class="bi-presets-label">{t('bible_import_presets')}</span>
        <div class="bi-preset-chips">
          {#each WEB_PRESETS as p}
            <button
              type="button"
              class="bi-chip"
              class:active={webSource === p.source && webCode === p.code}
              disabled={busy}
              onclick={() => applyPreset(p)}
            >
              {p.label}
            </button>
          {/each}
        </div>
      </div>

      <label class="bi-select-row">
        <span>{t('bible_import_provider')}</span>
        <select class="bi-select" bind:value={webSource} disabled={busy}>
          {#each WEB_SOURCES as s}
            <option value={s}>{s}</option>
          {/each}
        </select>
      </label>

      <Field
        label={t('bible_import_version_code')}
        placeholder={t('bible_import_version_code_ph')}
        bind:value={webCode}
        disabled={busy}
      />

      <Field
        label={t('bible_import_display_name')}
        placeholder={t('bible_import_display_name_ph')}
        bind:value={webName}
        disabled={busy}
        onkeydown={(e) => {
          if (e.key === 'Enter' && !busy) submitWeb();
        }}
      />
    {/if}

    {#if success}
      <p class="bi-ok">{success}</p>
    {/if}
    {#if error}
      <p class="bi-err">{error}</p>
    {/if}

    {#snippet footer()}
      <Button variant="secondary" size="sm" onclick={close} disabled={busy}>
        {success ? t('close') : t('cancel')}
      </Button>
      {#if mode === 'file'}
        <Button variant="primary" size="sm" onclick={submitFile} disabled={busy || !file}>
          {busy ? t('bible_import_working') : t('bible_import_go')}
        </Button>
      {:else}
        <Button
          variant="primary"
          size="sm"
          onclick={submitWeb}
          disabled={busy || !webName.trim() || !webCode.trim()}
        >
          {busy ? t('bible_import_adding') : t('bible_import_add_web')}
        </Button>
      {/if}
    {/snippet}
  </Dialog>
{/if}

<style>
  .bi-hint {
    margin: 0;
    font-size: var(--text-md);
    color: var(--text-2);
    line-height: var(--lh-md);
  }
  .bi-drop {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--sp-2);
    padding: var(--sp-4);
    border: 1px dashed var(--line-strong);
    border-radius: var(--r-md);
    background: var(--bg);
    text-align: center;
    cursor: pointer;
    transition: border-color var(--t-fast), background var(--t-fast);
  }
  .bi-drop:hover,
  .bi-drop.over {
    border-color: var(--accent);
    background: var(--accent-tint);
  }
  .bi-drop-text {
    font-size: var(--text-md);
    color: var(--text-2);
  }
  .bi-file-name {
    font-size: var(--text-md);
    font-weight: 600;
    color: var(--text-1);
    word-break: break-all;
  }
  .bi-file-size {
    font-size: var(--text-xs);
    color: var(--text-2);
  }
  .bi-select-row {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    font-size: var(--text-md);
    font-weight: 400;
    color: var(--text-2);
  }
  .bi-select {
    height: var(--h-md);
    padding: 0 var(--sp-3);
    background: var(--surface-2);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    color: var(--text-1);
    font-size: var(--text-md);
  }
  .bi-presets {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
  }
  .bi-presets-label {
    font-size: var(--text-xs);
    font-weight: 400;
    color: var(--text-2);
  }
  .bi-preset-chips {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
  .bi-chip {
    padding: var(--sp-1) var(--sp-3);
    border-radius: var(--r-sm);
    border: 1px solid var(--line-strong);
    background: var(--surface-2);
    color: var(--text-1);
    font-size: var(--text-xs);
    font-weight: 400;
    cursor: pointer;
    transition: border-color var(--t-fast), background var(--t-fast);
  }
  .bi-chip:hover:not(:disabled) {
    border-color: var(--accent);
  }
  .bi-chip.active {
    border-color: var(--accent);
    background: var(--accent-tint);
  }
  .bi-ok {
    margin: 0;
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--r-sm);
    background: var(--ok-tint);
    border: 1px solid var(--ok-line);
    color: var(--ok-text);
    font-size: var(--text-md);
  }
  .bi-err {
    margin: 0;
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--r-sm);
    background: var(--live-tint);
    border: 1px solid var(--live-line);
    color: var(--live-text);
    font-size: var(--text-md);
  }
</style>
