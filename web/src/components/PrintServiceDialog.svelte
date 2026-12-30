<script module>
  // The service note belongs to one service: it stays while the console is open but is not
  // saved in the settings (OpenLP doesn't keep it either).
  let lastFooter = '';
</script>

<script>
  import { onMount, tick, untrack } from 'svelte';
  import Icon from './Icon.svelte';
  import * as icons from '../lib/icons.js';
  import { api } from '../lib/api.js';
  import { ask } from '../lib/ask.js';
  import { PRINT_CSS, buildServiceSheet } from '../lib/printService.js';
  import { PER_PAGE, buildSlideDeck } from '../lib/slideDeck.js';
  import { itemThemeName } from '../lib/showLayout.js';
  import { noteOf, notesAt } from '../lib/slideNotes.js';
  import { indexKeys, slideRefFor, slideRefKey } from '../lib/layoutItems.js';
  import { overlaysApi } from '../lib/overlaysApi.js';
  import { useConsole } from '../lib/console/console.svelte.js';
  import Segmented from '../lib/ui/Segmented.svelte';
  import { comboFromEvent } from '../lib/shortcuts.js';
  import Button from '../lib/ui/Button.svelte';
  import Dialog from '../lib/ui/Dialog.svelte';

  /** OpenLP's Print Service dialog: options, live preview, Print (also "Save as PDF"), copy. */
  let {
    /** The slides of this item only, not the whole service. */
    only = null,
    onClose = () => {}
  } = $props();

  const { t, server, themes } = useConsole();
  const lang = $derived(server.lang);
  const settings = $derived(server.settings);
  // (An item of the service as it is now; one of the library as it was opened.)
  const service = $derived(only ? [server.service.find((i) => i.id === only.id) ?? only] : server.service);

  const DEFAULTS = {
    title: '',
    slide_text: true,
    page_break: false,
    notes: true,
    media_length: true,
    copyright: true,
    chords: false,
    zoom: 'width',
    layout: 'text',
    per_page: 2,
    deck_notes: false,
    deck_captions: true
  };
  const ZOOMS = [
    ['page', 'print_zoom_page'],
    ['width', 'print_zoom_width'],
    ['100', '100%'],
    ['75', '75%'],
    ['50', '50%']
  ];
  const PX_PER_MM = 96 / 25.4;

  let opts = $state({ ...DEFAULTS, ...(untrack(() => settings?.print) || {}) });
  let footer = $state(lastFooter);
  let lengths = $state({});
  let msg = $state('');
  let frame = $state(null);
  let frameReady = $state(false);
  let usageLogged = false;
  let saveTimer = null;
  let msgTimer = null;

  const slides = $derived(!!only || opts.layout === 'slides');

  // What the slides need, asked for only for them: each item's theme, the items placed on slides,
  // the notes of presentations.
  let themeOf = $state.raw({}); // by name
  let placed = $state.raw({}); // by slide (slideRefKey)
  let speaker = $state.raw({}); // by service item id
  let asked = 0; // answers still to come
  const lost = new Set(); // what didn't come: themes, and songs whose placed items are missing
  const themeName = (item) => itemThemeName(item, settings, (n) => themes.list.some((th) => th.name === n));
  const get = (promise, take, names = []) => {
    asked++;
    promise.then(take, () => names.forEach((n) => lost.add(n))).finally(() => asked--);
  };
  const namesWanted = $derived(slides ? [...new Set(service.map(themeName).filter(Boolean))].sort().join('\n') : '');
  $effect(() => {
    for (const name of namesWanted.split('\n')) if (name && !untrack(() => themeOf[name])) get(api.getTheme(name), (th) => (themeOf = { ...themeOf, [name]: th }), [name]);
  });
  const itemRef = (item) => {
    if (item.source_id == null) return null;
    return item.kind === 'song' ? { song_id: item.source_id } : item.kind === 'custom' ? { custom_id: item.source_id } : null;
  };
  const refsWanted = $derived(slides ? JSON.stringify([...new Set(service.map((i) => JSON.stringify(itemRef(i))))]) : '[]');
  $effect(() => {
    const refs = JSON.parse(refsWanted).map((r) => JSON.parse(r)).filter(Boolean);
    if (!refs.length) return;
    get(
      overlaysApi.index().then(async (index) => {
        const keys = [...indexKeys(index)];
        const own = ({ song_id, custom_id }) => (song_id != null ? `song:${song_id}:` : `custom:${custom_id}:`);
        const all = {};
        await Promise.all(
          refs
            .filter((r) => keys.some((k) => k.startsWith(own(r))))
            .map(async (r) => {
              for (const [key, items] of Object.entries((await overlaysApi.slideItemsOf(r)).items ?? {})) all[own(r) + key] = items;
            })
        );
        return all;
      }),
      (all) => (placed = all),
      untrack(() => service.filter(itemRef).map((i) => i.title))
    );
  });
  const speakerWanted = $derived(slides && opts.deck_notes ? service.filter((i) => i.kind === 'presentation').map((i) => i.id).join() : '');
  $effect(() => {
    if (speakerWanted) get(api.printSpeakerNotes(), (notes) => (speaker = notes), untrack(() => service.filter((i) => i.kind === 'presentation').map((i) => `${i.title} (${t('stage_speaker_notes')})`)));
  });

  /** What is said to whom on this slide: the item's note on its first, the team's, the speaker's. */
  function notesFor(item, idx) {
    const row = server.service.findIndex((i) => i.id === item.id);
    const team = row < 0 ? {} : notesAt(server.teamNotes, 'service', row);
    return [idx === 0 ? (item.notes || '').trim() : '', noteOf(team, idx), speaker[item.id]?.[idx]].filter(Boolean);
  }

  const sheet = $derived(
    slides
      ? buildSlideDeck(service, only ? { ...opts, title: only.title } : opts, {
          t,
          lang,
          themeFor: (item) => themeOf[themeName(item)] ?? null,
          notesFor,
          placedFor: (item, idx) => placed[slideRefKey(slideRefFor(item, idx))],
          customTags: server.customFormatTags,
          allCaps: server.allCaps,
          balance: settings?.balance_lines ?? false,
          imageBackground: settings?.image_background_color,
          slideNumbers: settings?.include_slide_number_in_footer
        })
      : {
          ...buildServiceSheet(service, { ...opts, footer }, { t, lang, lengths, customTags: settings?.custom_format_tags || [] }),
          css: PRINT_CSS,
          page: { w: 210, h: 297 }
        }
  );
  // The document is written once; later changes replace the page's contents so the preview
  // keeps its scroll position while the operator types.
  const initialHtml = untrack(() => sheet.html);
  let drawn = untrack(() => sheet.body);

  $effect(() => {
    lastFooter = footer;
  });

  // Play lengths of media items, asked for only while this dialog is open (mpv probes each
  // file once; the server keeps the answer).
  $effect(() => {
    if (slides || !opts.media_length) return;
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
    const { body, css, title } = sheet;
    if (!frameReady || !frame?.contentDocument) return;
    const doc = frame.contentDocument;
    const main = doc.querySelector('main.sheet');
    const style = doc.querySelector('style');
    if (style.textContent !== css) style.textContent = css;
    // (Not when only something else changed: the pictures would blink.)
    if (body !== drawn) main.innerHTML = drawn = body;
    doc.title = title;
    applyZoom();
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
    const [PAGE_W, PAGE_H] = [sheet.page.w * PX_PER_MM, sheet.page.h * PX_PER_MM];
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
    api.saveSettings({ print }).catch(() => {});
  }

  function flash(text) {
    msg = text;
    clearTimeout(msgTimer);
    msgTimer = setTimeout(() => (msg = ''), 3500);
  }

  // OpenLP logs each song as "printed" in song usage when the words are printed or copied.
  function logUsage() {
    if (usageLogged || !(slides || opts.slide_text) || !service.some((i) => i.kind === 'song')) return;
    usageLogged = true;
    api.printUsage(only?.id).catch(() => {});
  }

  // Slides are printed when their themes and pictures are here: one that isn't would be an empty page.
  let waiting = $state(false);
  async function printSheet() {
    const win = frame?.contentWindow;
    if (!win || waiting) return;
    if (slides) {
      waiting = true;
      const until = Date.now() + 20_000;
      const soon = () => new Promise((r) => setTimeout(r, 50));
      // (Drawn: the preview is the slides as they are now.)
      while (frame && (asked || !frameReady || drawn !== sheet.body) && Date.now() < until) await soon();
      await tick();
      const images = () => [...win.document.images];
      const failed = (img) => img.complete && !img.naturalWidth;
      // (One that failed before may be here now.)
      for (const img of images().filter(failed)) img.src = img.getAttribute('src');
      while (frame && images().some((img) => !img.complete) && Date.now() < until) await soon();
      waiting = false;
      if (!frame) return;
      const missing = [...new Set([...lost, ...images().filter((img) => !img.complete || failed(img)).map((img) => img.closest('.cell')?.dataset.name)])];
      if (missing.length) {
        const names = missing.slice(0, 5).join(', ') + (missing.length > 5 ? '…' : '');
        if (!(await ask(t('print_missing').replace('{names}', names), t('print_anyway'), { danger: false })) || !frame) return;
      }
    }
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
    if (comboFromEvent(e) === 'Ctrl+P') {
      // By the console's key rule, so it also works on a Bulgarian (Cyrillic) layout.
      e.preventDefault();
      printSheet();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<Dialog
  open flush
  class="pd-window" title={t('print_service').replace('…', '')} info={t('print_pdf_hint')} infoLabel={t('info')} width="1180px" height="920px"
  closeLabel={t('close')} onClose={close}
>
  <div class="pd-toolbar">
    <Button icon={icons.mdiPrinterOutline} variant="primary" size="sm" class="pd-btn primary" onclick={printSheet} disabled={waiting} title="Ctrl+P">{t('print_print')}</Button>
    {#if !slides}
    <Button icon={icons.mdiContentCopy} variant="secondary" size="sm" class="pd-btn" onclick={() => copy(false)}>{t('print_copy_text')}</Button>
    <Button icon={icons.mdiLanguageHtml5} variant="secondary" size="sm" class="pd-btn" onclick={() => copy(true)}>{t('print_copy_html')}</Button>
    {/if}
    <span class="pd-msg" role="status">{waiting ? t('print_loading') : msg}</span>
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
    <!-- (Nothing changes while the pictures are waited for.) -->
    <fieldset class="pd-options" disabled={waiting}>
      {#if !only}
        <Segmented
          bind:value={opts.layout}
          fullWidth
          ariaLabel={t('print_layout')}
          class="pd-layout"
          items={[{ value: 'text', label: t('print_layout_text') }, { value: 'slides', label: t('print_layout_slides') }]}
          onValueChange={persist}
        />
      {/if}
      {#if slides}
        <div class="pd-group">
          <label class="pd-row">
            {t('print_per_page')}
            <select class="pd-input" bind:value={opts.per_page} onchange={persist}>
              {#each PER_PAGE as n (n)}<option value={n}>{n}</option>{/each}
            </select>
          </label>
          <label class="pd-check">
            <input type="checkbox" bind:checked={opts.deck_notes} onchange={persist} />
            {t('print_opt_deck_notes')}
          </label>
          <label class="pd-check">
            <input type="checkbox" bind:checked={opts.deck_captions} onchange={persist} />
            {t('print_opt_deck_captions')}
          </label>
        </div>
      {:else}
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
      {/if}
    </fieldset>

    <iframe
      class="pd-preview"
      bind:this={frame}
      title={t('print_service')}
      srcdoc={initialHtml}
      onload={onFrameLoad}
    ></iframe>
  </div>
</Dialog>

<style>
  .pd-toolbar {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-2) var(--sp-3);
    border-bottom: 1px solid var(--line);
    flex-wrap: wrap;
  }
  .pd-msg {
    color: var(--ok-text);
    font-size: var(--text-md);
    min-width: 0;
  }
  .pd-zoom {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-md);
    color: var(--text-2);
  }
  .pd-zoom select,
  .pd-input {
    background: var(--bg);
    border: 1px solid var(--line-strong);
    color: var(--text-1);
    border-radius: var(--r-sm);
    padding: var(--sp-1) var(--sp-2);
    font: inherit;
    font-size: var(--text-md);
  }
  .pd-body {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 290px 1fr;
  }
  .pd-options {
    min-width: 0;
    margin: 0;
    padding: var(--sp-3);
    border: 0;
    border-right: 1px solid var(--line);
    background: var(--bg);
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    font-size: var(--text-md);
  }
  .pd-field {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    color: var(--text-2);
  }
  .pd-field .pd-input {
    width: 100%;
    resize: vertical;
  }
  .pd-group {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .pd-group-title {
    color: var(--text-2);
    font-size: var(--text-xs);
  }
  .pd-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
  }
  .pd-check {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-2);
    line-height: 1.3;
    cursor: pointer;
  }
  .pd-check input {
    margin-top: var(--sp-1);
  }
  .pd-check.sub {
    padding-left: var(--sp-6);
  }
  .pd-check.disabled {
    opacity: 0.45;
    cursor: default;
  }
  .pd-preview {
    width: 100%;
    height: 100%;
    border: 0;
    background: var(--paper-desk);
  }
  @media (max-width: 760px) {
    .pd-body {
      grid-template-columns: 1fr;
      grid-template-rows: auto 1fr;
    }
    .pd-options {
      border-right: 0;
      border-bottom: 1px solid var(--line);
      max-height: 40vh;
    }
  }
</style>
