<script>
  import { onMount, untrack } from 'svelte';
  import { api } from '../lib/api.js';
  import { tr } from '../lib/i18n.js';
  import * as icons from '../lib/icons.js';
  import { usesGermanNotation } from '../lib/chords.js';
  import { buildChordSheet } from '../lib/chordSheet.js';
  import { comboFromEvent } from '../lib/shortcuts.js';
  import Button from '../lib/ui/Button.svelte';
  import Dialog from '../lib/ui/Dialog.svelte';

  let { songId = null, settings = null, lang = 'en', onClose = () => {} } = $props();

  const t = (k) => tr(lang, k);
  const PAGE_W = 793.7;
  const PAGE_H = 1122.5;
  const ZOOMS = [
    ['page', 'print_zoom_page'],
    ['width', 'print_zoom_width'],
    ['100', '100%'],
    ['75', '75%']
  ];

  let song = $state(null);
  let error = $state('');
  let steps = $state(0);
  let notation = $state(untrack(() => settings?.chord_notation || 'english'));
  let showChords = $state(true);
  let showOrder = $state(true);
  let showMeta = $state(true);
  let largeText = $state(false);
  let zoom = $state('width');

  let frame = $state(null);
  let frameReady = $state(false);

  $effect(() => {
    const id = songId;
    if (id == null) return;
    untrack(() => {
      song = null;
      error = '';
      steps = 0;
      frameReady = false;
      api
        .getEditableSong(id)
        .then((data) => {
          song = data;
          const raws = (data.verses || []).map((v) => v.raw_text || '');
          if (usesGermanNotation(raws)) notation = 'german';
          else notation = settings?.chord_notation || 'english';
        })
        .catch((e) => (error = e.message));
    });
  });

  const sheet = $derived(
    song
      ? buildChordSheet(
          song,
          { steps, notation, showChords, showOrder, showMeta, largeText },
          { t, lang, customTags: settings?.custom_format_tags || [] }
        )
      : null
  );

  // Update preview iframe in place so scrolling stays put when transposing.
  $effect(() => {
    if (!sheet || !frameReady || !frame?.contentDocument) return;
    const doc = frame.contentDocument;
    const main = doc.querySelector('main.sheet');
    if (main) main.innerHTML = sheet.body;
    doc.body.className = sheet.largeText ? 'large' : '';
    doc.title = sheet.title;
  });

  $effect(() => {
    zoom;
    if (frameReady) applyZoom();
  });

  onMount(() => {
    const ro = new ResizeObserver(() => applyZoom());
    if (frame) ro.observe(frame);
    return () => ro.disconnect();
  });

  function applyZoom() {
    const doc = frame?.contentDocument;
    const main = doc?.querySelector('main.sheet');
    if (!main || !frame) return;
    const w = frame.clientWidth - 28;
    const h = frame.clientHeight - 28;
    let z;
    if (zoom === 'page') z = Math.min(w / PAGE_W, h / PAGE_H);
    else if (zoom === 'width') z = w / PAGE_W;
    else z = Number(zoom) / 100 || 1;
    main.style.zoom = String(Math.max(0.2, Math.min(z, 3)));
  }

  function onFrameLoad() {
    frameReady = true;
    applyZoom();
  }

  function transpose(delta) {
    steps = Math.max(-11, Math.min(11, steps + delta));
  }

  function printSheet() {
    const win = frame?.contentWindow;
    if (!win) return;
    win.focus();
    win.print();
  }

  function onKey(e) {
    if (songId == null) return;
    if (comboFromEvent(e) === 'Ctrl+P') {
      e.preventDefault();
      printSheet();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

{#if songId != null}
  <Dialog
    open
    flush
    class="cs-window"
    title={t('cs_title')}
    info={t('print_pdf_hint')}
    infoLabel={t('info')}
    width="1080px"
    height="860px"
    closeLabel={t('close')}
    {onClose}
  >
    <div class="cs-toolbar">
      <Button
        icon={icons.mdiPrinterOutline}
        variant="primary"
        size="sm"
        disabled={!sheet}
        onclick={printSheet}
        title="Ctrl+P"
      >
        {t('print_print')}
      </Button>

      <div class="cs-transpose">
        <span class="cs-label">{t('cs_transpose')}:</span>
        <Button variant="secondary" size="xs" onclick={() => transpose(-1)} disabled={!sheet?.hasChords}>−1</Button>
        <Button variant="secondary" size="xs" onclick={() => (steps = 0)} disabled={steps === 0}>
          {steps === 0 ? t('cs_original') : steps > 0 ? `+${steps}` : String(steps)}
        </Button>
        <Button variant="secondary" size="xs" onclick={() => transpose(1)} disabled={!sheet?.hasChords}>+1</Button>
        {#if sheet?.hasChords}
          <span class="cs-key-pill">
            {t('cs_key')}: <strong>{sheet.currentKey}</strong>
            {#if steps !== 0}
              <span class="cs-key-orig">({sheet.originalKey})</span>
            {/if}
          </span>
        {/if}
      </div>

      <p class="dialog-subject cs-subject"><span>{sheet?.title}</span></p>

      <label class="cs-zoom">
        {t('print_zoom')}
        <select bind:value={zoom}>
          {#each ZOOMS as [value, label]}
            <option {value}>{label.includes('%') ? label : t(label)}</option>
          {/each}
        </select>
      </label>
    </div>

    <div class="cs-body">
      <div class="cs-options">
        <label class="cs-field">
          <span>{t('cs_notation')}</span>
          <select class="cs-select" bind:value={notation}>
            <option value="english">{t('cs_notation_english')}</option>
            <option value="german">{t('cs_notation_german')}</option>
            <option value="neo_latin">{t('cs_notation_neo_latin')}</option>
          </select>
        </label>

        <div class="cs-checks">
          <label class="cs-check">
            <input type="checkbox" bind:checked={showChords} />
            {t('cs_show_chords')}
          </label>
          <label class="cs-check">
            <input type="checkbox" bind:checked={showOrder} />
            {t('cs_show_order')}
          </label>
          <label class="cs-check">
            <input type="checkbox" bind:checked={showMeta} />
            {t('cs_show_meta')}
          </label>
          <label class="cs-check">
            <input type="checkbox" bind:checked={largeText} />
            {t('cs_large_text')}
          </label>
        </div>

        {#if sheet && !sheet.hasChords}
          <p class="cs-hint">{t('cs_no_chords_hint')}</p>
        {/if}

        {#if song}
          <div class="cs-exports">
            <a class="cs-dl" href={api.songExportUrl(songId, 'openlyrics')} download>
              <Button variant="secondary" size="sm" icon={icons.mdiExport}>{t('export_openlyrics')}</Button>
            </a>
            <a class="cs-dl" href={api.songExportUrl(songId, 'chordpro')} download>
              <Button variant="secondary" size="sm" icon={icons.mdiExport}>{t('export_chordpro')}</Button>
            </a>
          </div>
        {/if}
      </div>

      <div class="cs-preview-wrap">
        {#if error}
          <div class="cs-state err">{error}</div>
        {:else if !sheet}
          <div class="cs-state">{t('cs_loading')}</div>
        {:else}
          <iframe
            class="cs-preview"
            bind:this={frame}
            title={sheet.title}
            srcdoc={untrack(() => sheet.html)}
            onload={onFrameLoad}
          ></iframe>
        {/if}
      </div>
    </div>
  </Dialog>
{/if}

<style>
  .cs-toolbar {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-2) var(--sp-3);
    border-bottom: 1px solid var(--line);
    flex-wrap: wrap;
  }
  .cs-transpose {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
    flex-wrap: wrap;
  }
  .cs-label {
    font-size: var(--text-md);
    color: var(--text-2);
    margin-right: var(--sp-1);
  }
  .cs-key-pill {
    font-size: var(--text-md);
    color: var(--text-2);
    margin-left: var(--sp-2);
  }
  .cs-key-pill strong {
    color: var(--text-1);
  }
  .cs-key-orig {
    color: var(--text-3);
  }
  .cs-subject {
    flex: 1;
    margin: 0;
  }
  .cs-zoom {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-md);
    color: var(--text-2);
  }
  .cs-zoom select,
  .cs-select {
    background: var(--bg);
    border: 1px solid var(--line-strong);
    color: var(--text-1);
    border-radius: var(--r-sm);
    padding: var(--sp-1) var(--sp-2);
    font: inherit;
    font-size: var(--text-md);
  }
  .cs-body {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 260px 1fr;
  }
  .cs-options {
    padding: var(--sp-3);
    border-right: 1px solid var(--line);
    background: var(--bg);
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    font-size: var(--text-md);
  }
  .cs-field {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    color: var(--text-2);
  }
  .cs-checks {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .cs-check {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    cursor: pointer;
    color: var(--text-1);
  }
  .cs-exports {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding-top: var(--sp-1);
    border-top: 1px solid var(--line);
  }
  .cs-dl {
    text-decoration: none;
  }
  .cs-dl :global(button) {
    width: 100%;
    justify-content: flex-start;
  }
  .cs-hint {
    margin: 0;
    color: var(--text-2);
    font-size: var(--text-xs);
    line-height: var(--lh-xs);
  }
  .cs-preview-wrap {
    position: relative;
    min-height: 0;
    background: var(--paper-desk);
    display: flex;
  }
  .cs-preview {
    width: 100%;
    height: 100%;
    border: 0;
    background: var(--paper-desk);
  }
  .cs-state {
    margin: auto;
    color: var(--text-1);
    font-size: var(--text-md);
  }
  .cs-state.err {
    color: var(--live-text);
  }
  @media (max-width: 760px) {
    .cs-body {
      grid-template-columns: 1fr;
      grid-template-rows: auto 1fr;
    }
    .cs-options {
      border-right: 0;
      border-bottom: 1px solid var(--line);
      max-height: 36vh;
    }
  }
</style>
