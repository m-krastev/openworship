<script module>
  // The service note belongs to one service: it stays while the console is open but is not
  // saved in the settings (OpenLP doesn't keep it either).
  let lastFooter = '';
</script>

<script>
  import { onMount, untrack } from 'svelte';
  import Icon from './Icon.svelte';
  import * as icons from '../lib/icons.js';
  import { api } from '../lib/api.js';
  import { tr } from '../lib/i18n.js';
  import { buildServiceSheet } from '../lib/printService.js';
  import { comboFromEvent } from '../lib/shortcuts.js';

  /** OpenLP's Print Service dialog: options, live preview, Print (also "Save as PDF"), copy. */
  let { service = [], settings = null, lang = 'en', onClose = () => {} } = $props();

  const t = (k) => tr(lang, k);

  const DEFAULTS = {
    title: '',
    slide_text: true,
    page_break: false,
    notes: true,
    media_length: true,
    copyright: true,
    chords: false,
    zoom: 'width'
  };
  const ZOOMS = [
    ['page', 'print_zoom_page'],
    ['width', 'print_zoom_width'],
    ['100', '100%'],
    ['75', '75%'],
    ['50', '50%']
  ];
  // 210 × 297 mm at 96 px per inch.
  const PAGE_W = 793.7;
  const PAGE_H = 1122.5;

  let opts = $state({ ...DEFAULTS, ...(untrack(() => settings?.print) || {}) });
  let footer = $state(lastFooter);
  let lengths = $state({});
  let msg = $state('');
  let frame = $state(null);
  let frameReady = $state(false);
  let usageLogged = false;
  let saveTimer = null;
  let msgTimer = null;

  const sheet = $derived(
    buildServiceSheet(
      service,
      { ...opts, footer },
      { t, lang, lengths, customTags: settings?.custom_format_tags || [] }
    )
  );
  // The document is written once; later changes replace the page's contents so the preview
  // keeps its scroll position while the operator types.
  const initialHtml = untrack(() => sheet.html);

  $effect(() => {
    lastFooter = footer;
  });

  // Play lengths of media items, asked for only while this dialog is open (mpv probes each
  // file once; the server keeps the answer).
  $effect(() => {
    if (!opts.media_length) return;
    const known = untrack(() => lengths);
    const paths = [...new Set(service.filter((i) => i.kind === 'media' && i.media_path).map((i) => i.media_path))].filter(
      (p) => !(p in known)
    );
    if (!paths.length) return;
    api
      .printMediaLengths(paths)
      .then((res) => (lengths = { ...lengths, ...res }))
      .catch(() => (lengths = { ...lengths, ...Object.fromEntries(paths.map((p) => [p, null])) }));
  });

  $effect(() => {
    const { body, title } = sheet;
    if (!frameReady || !frame?.contentDocument) return;
    const doc = frame.contentDocument;
    const main = doc.querySelector('main.sheet');
    if (main) main.innerHTML = body;
    doc.title = title;
  });

  $effect(() => {
    opts.zoom;
    if (frameReady) applyZoom();
  });

  onMount(() => {
    const ro = new ResizeObserver(() => applyZoom());
    if (frame) ro.observe(frame);
    return () => {
      ro.disconnect();
      if (saveTimer) flushSave();
      clearTimeout(msgTimer);
    };
  });

  function applyZoom() {
    const doc = frame?.contentDocument;
    const main = doc?.querySelector('main.sheet');
    if (!main) return;
    const w = frame.clientWidth - 28;
    const h = frame.clientHeight - 28;
    let z;
    if (opts.zoom === 'page') z = Math.min(w / PAGE_W, h / PAGE_H);
    else if (opts.zoom === 'width') z = w / PAGE_W;
    else z = Number(opts.zoom) / 100 || 1;
    main.style.zoom = String(Math.max(0.2, Math.min(z, 3)));
  }

  function onFrameLoad() {
    frameReady = true;
    applyZoom();
  }

  // Options are remembered in the settings, like OpenLP's advanced/print … keys.
  function persist() {
    clearTimeout(saveTimer);
    saveTimer = setTimeout(flushSave, 400);
  }

  function flushSave() {
    clearTimeout(saveTimer);
    saveTimer = null;
    if (!settings) return;
    const print = $state.snapshot(opts);
    if (JSON.stringify(print) === JSON.stringify({ ...DEFAULTS, ...(settings.print || {}) })) return;
    api.saveSettings({ ...settings, print }).catch(() => {});
  }

  function flash(text) {
    msg = text;
    clearTimeout(msgTimer);
    msgTimer = setTimeout(() => (msg = ''), 3500);
  }

  // OpenLP logs each song as "printed" in song usage when the words are printed or copied.
  function logUsage() {
    if (usageLogged || !opts.slide_text || !service.some((i) => i.kind === 'song')) return;
    usageLogged = true;
    api.printUsage().catch(() => {});
  }

  function printSheet() {
    const win = frame?.contentWindow;
    if (!win) return;
    logUsage();
    win.focus();
    win.print();
  }

  function fallbackCopy(text) {
    const ta = document.createElement('textarea');
    ta.value = text;
    ta.setAttribute('readonly', '');
    ta.style.position = 'fixed';
    ta.style.opacity = '0';
    document.body.appendChild(ta);
    ta.select();
    const ok = document.execCommand('copy');
    ta.remove();
    if (!ok) throw new Error('clipboard not available');
  }

  async function copy(asHtml) {
    const { text, html } = sheet;
    try {
      if (asHtml && window.isSecureContext && window.ClipboardItem && navigator.clipboard?.write) {
        // Rich HTML for Word or e-mail; the HTML source as plain text, as OpenLP copies it.
        await navigator.clipboard.write([
          new ClipboardItem({
            'text/html': new Blob([html], { type: 'text/html' }),
            'text/plain': new Blob([html], { type: 'text/plain' })
          })
        ]);
      } else if (window.isSecureContext && navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(asHtml ? html : text);
      } else {
        fallbackCopy(asHtml ? html : text);
      }
      logUsage();
      flash(t('print_copied'));
    } catch (e) {
      try {
        fallbackCopy(asHtml ? html : text);
        logUsage();
        flash(t('print_copied'));
      } catch {
        flash(t('print_copy_failed').replace('{msg}', e.message));
      }
    }
  }

  function close() {
    if (saveTimer) flushSave();
    onClose();
  }

  function onKey(e) {
    if (e.key === 'Escape') {
      e.preventDefault();
      close();
    } else if (comboFromEvent(e) === 'Ctrl+P') {
      // By the console's key rule, so it also works on a Bulgarian (Cyrillic) layout.
      e.preventDefault();
      printSheet();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="pd-backdrop">
  <div class="pd-window" role="dialog" aria-modal="true" aria-label={t('print_service')}>
    <div class="pd-header">
      <strong>{t('print_service').replace('…', '')}</strong>
      <button class="pd-close" title={t('close')} onclick={close}>×</button>
    </div>

    <div class="pd-toolbar">
      <button class="pd-btn primary" onclick={printSheet} title="Ctrl+P">
        <Icon path={icons.mdiPrinterOutline} size={16} />
        {t('print_print')}
      </button>
      <button class="pd-btn" onclick={() => copy(false)}>
        <Icon path={icons.mdiContentCopy} size={15} />
        {t('print_copy_text')}
      </button>
      <button class="pd-btn" onclick={() => copy(true)}>
        <Icon path={icons.mdiLanguageHtml5} size={15} />
        {t('print_copy_html')}
      </button>
      <span class="pd-msg" role="status">{msg}</span>
      <label class="pd-zoom">
        {t('print_zoom')}
        <select bind:value={opts.zoom} onchange={persist}>
          {#each ZOOMS as [value, label]}
            <option {value}>{label.includes('%') ? label : t(label)}</option>
          {/each}
        </select>
      </label>
    </div>

    <div class="pd-body">
      <div class="pd-options">
        <label class="pd-field">
          <span>{t('print_title_label')}</span>
          <input class="pd-input" type="text" bind:value={opts.title} placeholder={t('print_default_title')} oninput={persist} />
        </label>
        <label class="pd-field">
          <span>{t('print_footer_label')}</span>
          <textarea class="pd-input" rows="3" bind:value={footer} placeholder={t('print_footer_ph')}></textarea>
        </label>

        <div class="pd-group">
          <div class="pd-group-title">{t('print_options')}</div>
          <label class="pd-check">
            <input type="checkbox" bind:checked={opts.slide_text} onchange={persist} />
            {t('print_opt_slide_text')}
          </label>
          <label class="pd-check sub" class:disabled={!opts.slide_text}>
            <input type="checkbox" bind:checked={opts.chords} disabled={!opts.slide_text} onchange={persist} />
            {t('print_opt_chords')}
          </label>
          <label class="pd-check sub" class:disabled={!opts.slide_text}>
            <input type="checkbox" bind:checked={opts.page_break} disabled={!opts.slide_text} onchange={persist} />
            {t('print_opt_page_break')}
          </label>
          <label class="pd-check">
            <input type="checkbox" bind:checked={opts.copyright} onchange={persist} />
            {t('print_opt_copyright')}
          </label>
          <label class="pd-check">
            <input type="checkbox" bind:checked={opts.notes} onchange={persist} />
            {t('print_opt_notes')}
          </label>
          <label class="pd-check">
            <input type="checkbox" bind:checked={opts.media_length} onchange={persist} />
            {t('print_opt_media')}
          </label>
        </div>

        <p class="pd-hint">{t('print_pdf_hint')}</p>
      </div>

      <iframe
        class="pd-preview"
        bind:this={frame}
        title={t('print_service')}
        srcdoc={initialHtml}
        onload={onFrameLoad}
      ></iframe>
    </div>
  </div>
</div>

<style>
  .pd-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.68);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 80;
    padding: 12px;
  }
  .pd-window {
    width: min(1180px, 100%);
    height: min(920px, 100%);
    background: #141923;
    border: 1px solid #2b364d;
    border-radius: 8px;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .pd-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 8px 12px;
    background: #1b2230;
    border-bottom: 1px solid #2b364d;
    font-size: 0.92rem;
  }
  .pd-close {
    background: transparent;
    border: none;
    color: #94a3b8;
    font-size: 1.3rem;
    line-height: 1;
    padding: 0 6px;
    cursor: pointer;
  }
  .pd-close:hover {
    color: #fff;
  }
  .pd-toolbar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 12px;
    border-bottom: 1px solid #263044;
    flex-wrap: wrap;
  }
  .pd-btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    background: var(--panel-2, #26262b);
    border: 1px solid var(--border, #34343c);
    color: var(--text, #f4f4f5);
    border-radius: 5px;
    padding: 6px 11px;
    font-size: 0.85rem;
    cursor: pointer;
  }
  .pd-btn:hover {
    border-color: #4b5563;
  }
  .pd-btn.primary {
    background: var(--accent, #3b82f6);
    border-color: var(--accent, #3b82f6);
    color: #fff;
  }
  .pd-msg {
    color: #86efac;
    font-size: 0.82rem;
    min-width: 0;
  }
  .pd-zoom {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 0.82rem;
    color: var(--muted, #a1a1aa);
  }
  .pd-zoom select,
  .pd-input {
    background: #0f131b;
    border: 1px solid #2b364d;
    color: var(--text, #f4f4f5);
    border-radius: 4px;
    padding: 5px 7px;
    font: inherit;
    font-size: 0.85rem;
  }
  .pd-body {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 290px 1fr;
  }
  .pd-options {
    padding: 12px;
    border-right: 1px solid #263044;
    background: #10141d;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 12px;
    font-size: 0.85rem;
  }
  .pd-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: var(--muted, #a1a1aa);
  }
  .pd-field .pd-input {
    width: 100%;
    resize: vertical;
  }
  .pd-group {
    display: flex;
    flex-direction: column;
    gap: 7px;
  }
  .pd-group-title {
    color: var(--muted, #a1a1aa);
    font-size: 0.78rem;
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }
  .pd-check {
    display: flex;
    align-items: flex-start;
    gap: 7px;
    line-height: 1.3;
    cursor: pointer;
  }
  .pd-check input {
    margin-top: 2px;
  }
  .pd-check.sub {
    padding-left: 20px;
  }
  .pd-check.disabled {
    opacity: 0.45;
    cursor: default;
  }
  .pd-hint {
    margin: 0;
    color: var(--muted, #a1a1aa);
    font-size: 0.78rem;
    line-height: 1.35;
  }
  .pd-preview {
    width: 100%;
    height: 100%;
    border: 0;
    background: #5d6068;
  }
  @media (max-width: 760px) {
    .pd-body {
      grid-template-columns: 1fr;
      grid-template-rows: auto 1fr;
    }
    .pd-options {
      border-right: 0;
      border-bottom: 1px solid #263044;
      max-height: 40vh;
    }
  }
</style>
