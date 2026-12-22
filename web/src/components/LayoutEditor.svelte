<script>
  // The layout editor: positioned items (text, countdown, clock, picture, ticker) on one slide
  // of a song or custom slide, or in an overlay. A 16:9 canvas shows the slide underneath (theme
  // and text; a sample slide for an overlay) with the items drawn exactly as the projector draws
  // them. Drag to move, handles to resize, snapping to the canvas centre and edges and to other
  // items (Alt while dragging: no snapping); arrows nudge (Shift: more), Delete removes,
  // Ctrl/Cmd+Z undoes. Save writes through the API; a slide or overlay on screen updates at once.
  // Pointer events throughout, so mouse, pen and touch all work.
  import { onMount, tick } from 'svelte';
  import {
    mdiArrangeBringForward,
    mdiArrangeSendBackward,
    mdiClockOutline,
    mdiClose,
    mdiDeleteOutline,
    mdiFolderOpenOutline,
    mdiFormatAlignCenter,
    mdiFormatAlignLeft,
    mdiFormatAlignRight,
    mdiFormatText,
    mdiImageMultipleOutline,
    mdiImageOutline,
    mdiTextShort,
    mdiTimerOutline,
    mdiUndo
  } from '@mdi/js';
  import Icon from './Icon.svelte';
  import SlideCanvas from './SlideCanvas.svelte';
  import { api } from '../lib/api.js';
  import { overlaysApi } from '../lib/overlaysApi.js';
  import { tr } from '../lib/i18n.js';
  import { comboFromEvent } from '../lib/shortcuts.js';
  import { MAX_ITEMS, MAX_NAME, newItem, normalizeItem, normalizeItems, normalizeOverlay, slideRefFor, validColor } from '../lib/layoutItems.js';
  import { HANDLES, createHistory, moveRect, nudgeRect, resizeRect, snapMove, snapResize, toPercent } from '../lib/layoutGeometry.js';

  let {
    /** 'slide': items on item.slides[index]; 'overlay': the items of `overlay`. */
    mode = 'slide',
    item = null,
    index = 0,
    overlay = null,
    /** The theme of the slide underneath (or of what is live, for an overlay). */
    theme = null,
    media = null,
    /** Overlay mode: the slide shown underneath (the live one), else a sample. */
    sampleSlide = null,
    allCaps = false,
    customFormatTags = [],
    imageBackground = '#000000',
    lang = 'en',
    /** The console runs on the computer running OpenWorship: the file dialog can open. */
    isLocal = false,
    onClose = () => {},
    onSaved = () => {}
  } = $props();
  const t = (k) => tr(lang, k);

  const TYPES = [
    { type: 'text', icon: mdiFormatText, label: 'le_add_text' },
    { type: 'countdown', icon: mdiTimerOutline, label: 'le_add_countdown' },
    { type: 'clock', icon: mdiClockOutline, label: 'le_add_clock' },
    { type: 'image', icon: mdiImageOutline, label: 'le_add_image' },
    { type: 'ticker', icon: mdiTextShort, label: 'le_add_ticker' }
  ];
  const typeLabel = (type) => t(TYPES.find((x) => x.type === type)?.label ?? 'le_add_text');

  // --- What is edited ---
  let ref = $derived(mode === 'slide' ? slideRefFor(item, index) : null);
  let slide = $derived(mode === 'slide' ? (item?.slides?.[index] ?? null) : null);
  let items = $state([]);
  let loaded = $state(mode === 'overlay');
  let name = $state(overlay?.name ?? '');
  let obs = $state(!!overlay?.obs);
  let hideWhenDone = $state(!!overlay?.hide_when_done);
  let selectedId = $state(null);
  let guides = $state([]);
  let dirty = $state(false);
  let saving = $state(false);
  let error = $state('');
  let imgPicker = $state(null); // { items, loading, error } while the Images library list is open

  let selected = $derived(items.find((i) => i.id === selectedId) ?? null);
  let title = $derived(
    mode === 'slide'
      ? t('le_title_slide').replace('{title}', item?.title ?? '').replace('{tag}', slide?.tag ?? '')
      : t('le_title_overlay').replace('{name}', name || t('ov_unnamed'))
  );
  // The slide drawn under the items.
  let underSlide = $derived(mode === 'slide' ? slide : (sampleSlide ?? { id: 'le-sample', tag: '', text: t('le_sample_text'), footer: null }));
  let editingOverlay = $derived(mode === 'overlay' ? [{ id: 'le-editing', items, since_ms: null, hide_when_done: false }] : null);
  let editingSlideItems = $derived(mode === 'slide' ? { items, since: null } : null);

  onMount(async () => {
    rootEl?.focus({ preventScroll: true });
    if (mode === 'overlay') {
      items = normalizeItems(overlay?.items);
      return;
    }
    if (!ref) {
      loaded = true;
      return;
    }
    try {
      const all = (await overlaysApi.slideItemsOf(ref)).items || {};
      items = normalizeItems(all[ref.song_id != null ? ref.key : String(ref.index)]);
    } catch (e) {
      error = t('le_error').replace('{msg}', e.message);
    } finally {
      loaded = true;
    }
  });

  // --- Undo ---
  const history = createHistory(100);
  let canUndo = $state(false);
  let lastKey = null;
  /** Remember the items before a change. Changes with the same key in a row (typing in one
      field, nudging one item) are one undo step. */
  function change(key = null) {
    if (key == null || key !== lastKey) {
      history.push($state.snapshot(items));
      canUndo = true;
    }
    lastKey = key;
    dirty = true;
  }
  function undo() {
    const prev = history.undo();
    canUndo = history.size > 0;
    lastKey = null;
    if (!prev) return;
    items = prev;
    if (!items.some((i) => i.id === selectedId)) selectedId = null;
    dirty = true;
  }

  // --- Items ---
  function addItem(type) {
    if (items.length >= MAX_ITEMS) {
      error = t('le_too_many').replace('{n}', String(MAX_ITEMS));
      return;
    }
    const text = type === 'text' ? t('le_new_text') : type === 'ticker' ? t('le_new_ticker') : '';
    const it = newItem(type, text);
    // Several new items of a kind don't land exactly on top of each other.
    let n = 0;
    while (n < 10 && items.some((o) => o.type === type && Math.abs(o.x - it.x) < 0.5 && Math.abs(o.y - it.y) < 0.5)) {
      const moved = moveRect(it, 3, 3);
      it.x = moved.x;
      it.y = moved.y;
      n++;
    }
    change();
    items = [...items, it];
    selectedId = it.id;
    error = '';
  }

  function removeSelected() {
    if (!selected) return;
    change();
    items = items.filter((i) => i.id !== selectedId);
    selectedId = null;
  }

  function reorder(delta) {
    const i = items.findIndex((x) => x.id === selectedId);
    const j = i + delta;
    if (i < 0 || j < 0 || j >= items.length) return;
    change();
    const next = [...items];
    [next[i], next[j]] = [next[j], next[i]];
    items = next;
  }

  /** Change the selected item: `mutate` gets a plain copy; the result is checked like the
      server checks it. */
  function update(key, mutate) {
    const i = items.findIndex((x) => x.id === selectedId);
    if (i < 0) return;
    change(key ? `${selectedId}:${key}` : null);
    const copy = $state.snapshot(items[i]);
    mutate(copy);
    const clean = normalizeItem(copy);
    if (clean) items[i] = clean;
  }

  function setRect(id, r) {
    const i = items.findIndex((x) => x.id === id);
    if (i >= 0) items[i] = { ...items[i], x: r.x, y: r.y, w: r.w, h: r.h };
    dirty = true;
  }

  // --- Pointer: move and resize ---
  let rootEl = $state(null);
  let layerEl = $state(null);
  let layerW = $state(0);
  let layerH = $state(0);
  // Snap within 7 screen pixels, whatever size the canvas is drawn at.
  let thrX = $derived(layerW > 0 ? (7 / layerW) * 100 : 1);
  let thrY = $derived(layerH > 0 ? (7 / layerH) * 100 : 1);
  let drag = null;

  function pct(e) {
    return toPercent(e.clientX, e.clientY, layerEl.getBoundingClientRect());
  }

  function startDrag(e, it, handle = null) {
    if (e.pointerType === 'mouse' && e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    selectedId = it.id;
    rootEl?.focus({ preventScroll: true });
    drag = { id: it.id, handle, start: pct(e), orig: { x: it.x, y: it.y, w: it.w, h: it.h }, pushed: false };
    try {
      layerEl.setPointerCapture(e.pointerId);
    } catch {
      // not capturable (synthetic event): moves still arrive while over the canvas
    }
  }

  function onMove(e) {
    if (!drag) return;
    const p = pct(e);
    const dx = p.x - drag.start.x;
    const dy = p.y - drag.start.y;
    if (!drag.pushed) {
      // A click that doesn't move is not a change.
      if (Math.abs(dx) < 0.15 && Math.abs(dy) < 0.15) return;
      change();
      drag.pushed = true;
    }
    const others = items.filter((i) => i.id !== drag.id);
    let res;
    if (drag.handle) {
      const r = resizeRect(drag.orig, drag.handle, dx, dy);
      res = e.altKey ? { rect: r, guides: [] } : snapResize(r, drag.handle, others, thrX, thrY);
    } else {
      const r = moveRect(drag.orig, dx, dy);
      res = e.altKey ? { rect: r, guides: [] } : snapMove(r, others, thrX, thrY);
    }
    guides = res.guides;
    setRect(drag.id, res.rect);
  }

  function endDrag() {
    drag = null;
    guides = [];
    lastKey = null;
  }

  function onLayerDown(e) {
    // On the empty canvas: nothing selected.
    if (e.target === layerEl) selectedId = null;
    rootEl?.focus({ preventScroll: true });
  }

  // --- Keys ---
  // The editor window keeps the keyboard: after a toolbar button (so Space or Enter doesn't
  // press it again and add a second item), after a click on the dark backdrop, and when the
  // focused control goes away (a button that becomes disabled, the picture picker closing).
  function refocus() {
    rootEl?.focus({ preventScroll: true });
  }
  const tool = (fn) => () => {
    fn();
    refocus();
  };
  function onBackdropDown(e) {
    if (e.target !== e.currentTarget) return;
    e.preventDefault();
    refocus();
  }
  function onWindowKey(e) {
    // Keys that reach the window from inside the editor were handled there already.
    if (e.target === document.body || e.target === document.documentElement) onKey(e);
  }

  function onKey(e) {
    const tag = e.target?.tagName;
    const typing = tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || e.target?.isContentEditable;
    const mod = e.ctrlKey || e.metaKey;
    // Ctrl+Z by the key's place too: a Bulgarian layout types "ю" / "з" there.
    if (comboFromEvent(e) === 'Ctrl+Z') {
      if (typing) return; // the field's own undo
      e.preventDefault();
      e.stopPropagation();
      undo();
      return;
    }
    if (typing || mod || e.altKey) return;
    if (selected && e.key.startsWith('Arrow')) {
      const r = nudgeRect(selected, e.key, e.shiftKey);
      if (!r) return;
      e.preventDefault();
      e.stopPropagation();
      change(`${selectedId}:nudge`);
      setRect(selectedId, r);
    } else if (selected && (e.key === 'Delete' || e.key === 'Backspace')) {
      e.preventDefault();
      e.stopPropagation();
      removeSelected();
    } else if (e.key === 'Escape') {
      e.stopPropagation();
      if (imgPicker) imgPicker = null;
      else selectedId = null;
    }
  }

  // --- Pictures ---
  async function openImageLibrary() {
    imgPicker = { loading: true, items: [], error: '' };
    try {
      const tree = await api.libTree('images');
      imgPicker = { loading: false, items: (tree.items || []).filter((i) => i.exists !== false), error: '' };
    } catch (e) {
      imgPicker = { loading: false, items: [], error: e.message };
    }
  }
  function choosePicture(path) {
    imgPicker = null;
    update(null, (c) => {
      c.image = { ...(c.image || {}), path };
    });
  }
  async function pickFile() {
    try {
      const r = await overlaysApi.pickImage();
      if (r?.path) choosePicture(r.path);
    } catch (e) {
      error = t('le_error').replace('{msg}', e.message);
    }
  }
  const baseName = (p) => (p || '').split(/[\\/]/).pop();

  // --- Fields ---
  const hex6 = (c) => {
    if (!validColor(c)) return '#ffffff';
    const h = c.slice(1);
    return h.length <= 4 ? `#${[...h.slice(0, 3)].map((x) => x + x).join('')}` : `#${h.slice(0, 6)}`;
  };
  const num = (e) => Number(e.currentTarget.value);
  const pad2 = (n) => String(n).padStart(2, '0');
  function timeValue(s) {
    const m = String(s || '').match(/^(\d{1,2}):(\d{2})(?::(\d{2}))?$/);
    return m ? `${pad2(m[1])}:${m[2]}${m[3] ? `:${m[3]}` : ''}` : '10:00';
  }

  // --- Save / close ---
  async function save() {
    if (saving) return;
    saving = true;
    error = '';
    try {
      const clean = normalizeItems($state.snapshot(items));
      if (mode === 'slide') {
        await overlaysApi.saveSlideItems(ref, clean);
      } else {
        await overlaysApi.save(
          normalizeOverlay({ id: overlay.id, name: name.trim() || t('ov_unnamed'), items: clean, obs, hide_when_done: hideWhenDone })
        );
      }
      dirty = false;
      onSaved();
      onClose();
    } catch (e) {
      error = t('le_error').replace('{msg}', e.message);
    } finally {
      saving = false;
    }
  }

  function close() {
    if (dirty && !confirm(t('le_discard_confirm'))) return;
    onClose();
  }

  // The properties panel opens on the newest selection.
  let propsEl = $state(null);
  $effect(() => {
    void selectedId;
    tick().then(() => propsEl?.scrollTo?.({ top: 0 }));
  });
</script>

<svelte:window onkeydown={onWindowKey} />

<div class="le-backdrop" role="presentation" onpointerdown={onBackdropDown}>
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    class="le-window"
    role="dialog"
    aria-modal="true"
    aria-label={title}
    tabindex="-1"
    bind:this={rootEl}
    onkeydown={onKey}
  >
    <header class="le-head">
      <strong class="le-title" title={title}>{title}</strong>
      <button type="button" class="le-x" title={t('cancel')} aria-label={t('cancel')} onclick={close}><Icon path={mdiClose} size={18} /></button>
    </header>

    <div class="le-toolbar" role="toolbar" aria-label={t('le_add')}>
      <span class="le-tool-label">{t('le_add')}</span>
      {#each TYPES as ty (ty.type)}
        <button type="button" class="le-tool" data-add={ty.type} disabled={!loaded || (mode === 'slide' && !ref)} onclick={tool(() => addItem(ty.type))}>
          <Icon path={ty.icon} size={16} /><span>{t(ty.label)}</span>
        </button>
      {/each}
      <span class="le-sep" aria-hidden="true"></span>
      <button type="button" class="le-tool icon" title={t('le_undo')} aria-label={t('le_undo')} disabled={!canUndo} onclick={tool(undo)}><Icon path={mdiUndo} size={16} /></button>
      <button type="button" class="le-tool icon" title={t('le_backward')} aria-label={t('le_backward')} disabled={!selected} onclick={tool(() => reorder(-1))}><Icon path={mdiArrangeSendBackward} size={16} /></button>
      <button type="button" class="le-tool icon" title={t('le_forward')} aria-label={t('le_forward')} disabled={!selected} onclick={tool(() => reorder(1))}><Icon path={mdiArrangeBringForward} size={16} /></button>
      <button type="button" class="le-tool icon danger" title={t('le_delete_item')} aria-label={t('le_delete_item')} disabled={!selected} onclick={tool(removeSelected)}><Icon path={mdiDeleteOutline} size={16} /></button>
    </div>

    <div class="le-body">
      <div class="le-stage-col">
        <div class="le-canvas">
          <SlideCanvas
            slide={underSlide}
            {theme}
            {media}
            propsLayer={null}
            mask="normal"
            {allCaps}
            {customFormatTags}
            animate={false}
            showProps={false}
            {imageBackground}
            slideItems={editingSlideItems}
            overlays={editingOverlay}
          />
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div
            class="le-layer"
            bind:this={layerEl}
            bind:clientWidth={layerW}
            bind:clientHeight={layerH}
            onpointerdown={onLayerDown}
            onpointermove={onMove}
            onpointerup={endDrag}
            onpointercancel={endDrag}
            onlostpointercapture={endDrag}
          >
            {#each items as it (it.id)}
              <div
                class="le-hit"
                class:sel={it.id === selectedId}
                data-item={it.id}
                data-type={it.type}
                style="left: {it.x}%; top: {it.y}%; width: {it.w}%; height: {it.h}%;"
                onpointerdown={(e) => startDrag(e, it)}
              >
                {#if it.type === 'image' && !it.image?.path}
                  <span class="le-empty-pic">{t('le_image_none')}</span>
                {/if}
                {#if it.id === selectedId}
                  {#each HANDLES as h (h)}
                    <span class="le-handle h-{h}" data-handle={h} onpointerdown={(e) => startDrag(e, it, h)}></span>
                  {/each}
                {/if}
              </div>
            {/each}
            {#each guides as g, gi (gi)}
              <span class="le-guide {g.axis}" style="{g.axis === 'x' ? 'left' : 'top'}: {g.pos}%;"></span>
            {/each}
          </div>
        </div>
        <p class="le-hint">{mode === 'slide' && loaded && !ref ? t('le_slide_no_items') : t('le_hint_keys')}</p>
      </div>

      <aside class="le-props" bind:this={propsEl}>
        {#if mode === 'overlay'}
          <section class="le-group">
            <label class="le-field">
              <span>{t('le_overlay_name')}</span>
              <input class="le-input" type="text" maxlength={MAX_NAME} bind:value={name} oninput={() => (dirty = true)} />
            </label>
            <label class="le-check">
              <input type="checkbox" bind:checked={obs} onchange={() => (dirty = true)} />
              <span>{t('le_overlay_obs')}</span>
            </label>
            <label class="le-check">
              <input type="checkbox" bind:checked={hideWhenDone} onchange={() => (dirty = true)} />
              <span>{t('le_overlay_hide_done')}</span>
            </label>
          </section>
        {/if}

        {#if !selected}
          <p class="le-note">{t('le_no_selection')}</p>
        {:else}
          {@const it = selected}
          <section class="le-group">
            <h4>{typeLabel(it.type)}</h4>

            {#if it.type !== 'image'}
              <label class="le-field">
                <span>{t('le_text')}</span>
                <textarea
                  class="le-input"
                  rows={it.type === 'text' ? 3 : 2}
                  value={it.text}
                  oninput={(e) => { const v = e.currentTarget.value; update('text', (c) => (c.text = v)); }}
                ></textarea>
              </label>
              {#if it.type === 'countdown' || it.type === 'clock'}
                <p class="le-note small">{t('le_text_time_hint')}</p>
              {/if}
            {/if}

            {#if it.type === 'countdown'}
              {@const cd = it.countdown}
              <fieldset class="le-radio">
                <legend>{t('le_cd_mode')}</legend>
                <label><input type="radio" name="cd-mode" checked={cd.mode === 'time'} onchange={() => update(null, (c) => (c.countdown.mode = 'time'))} /> {t('le_cd_to_time')}</label>
                <label><input type="radio" name="cd-mode" checked={cd.mode === 'duration'} onchange={() => update(null, (c) => (c.countdown.mode = 'duration'))} /> {t('le_cd_duration')}</label>
              </fieldset>
              {#if cd.mode === 'time'}
                <label class="le-field">
                  <span>{t('le_cd_time')}</span>
                  <input
                    class="le-input"
                    type="time"
                    step={timeValue(cd.time).length > 5 ? 1 : 60}
                    value={timeValue(cd.time)}
                    onchange={(e) => { const v = e.currentTarget.value; if (v) update(null, (c) => (c.countdown.time = v)); }}
                  />
                </label>
              {:else}
                <div class="le-pair">
                  <label class="le-field">
                    <span>{t('le_cd_minutes')}</span>
                    <input class="le-input" type="number" min="0" max="1440" value={Math.floor(cd.duration / 60)}
                      onchange={(e) => { const m = Math.max(0, num(e) || 0); update(null, (c) => (c.countdown.duration = Math.max(1, m * 60 + (c.countdown.duration % 60)))); }} />
                  </label>
                  <label class="le-field">
                    <span>{t('le_cd_seconds')}</span>
                    <input class="le-input" type="number" min="0" max="59" value={cd.duration % 60}
                      onchange={(e) => { const s = Math.min(59, Math.max(0, num(e) || 0)); update(null, (c) => (c.countdown.duration = Math.max(1, Math.floor(c.countdown.duration / 60) * 60 + s))); }} />
                  </label>
                </div>
              {/if}
              <label class="le-field">
                <span>{t('le_cd_format')}</span>
                <select class="le-input" value={cd.format} onchange={(e) => { const v = e.currentTarget.value; update(null, (c) => (c.countdown.format = v)); }}>
                  <option value="mm:ss">mm:ss</option>
                  <option value="h:mm:ss">h:mm:ss</option>
                </select>
              </label>
              <label class="le-field">
                <span>{t('le_cd_at_zero')}</span>
                <select class="le-input" value={cd.at_zero} onchange={(e) => { const v = e.currentTarget.value; update(null, (c) => (c.countdown.at_zero = v)); }}>
                  <option value="zero">{t('le_cd_zero_zero')}</option>
                  <option value="hide">{t('le_cd_zero_hide')}</option>
                  <option value="text">{t('le_cd_zero_text')}</option>
                </select>
              </label>
              {#if cd.at_zero === 'text'}
                <label class="le-field">
                  <span>{t('le_cd_zero_text_label')}</span>
                  <input class="le-input" type="text" value={cd.zero_text}
                    oninput={(e) => { const v = e.currentTarget.value; update('zero_text', (c) => (c.countdown.zero_text = v)); }} />
                </label>
              {/if}
            {:else if it.type === 'clock'}
              <label class="le-check">
                <input type="checkbox" checked={it.clock?.seconds} onchange={(e) => { const v = e.currentTarget.checked; update(null, (c) => (c.clock = { seconds: v })); }} />
                <span>{t('le_clock_seconds')}</span>
              </label>
            {:else if it.type === 'image'}
              <p class="le-note pic-name" title={it.image?.path || ''}>{it.image?.path ? baseName(it.image.path) : t('le_image_none')}</p>
              <div class="le-row">
                <button type="button" class="le-btn" onclick={openImageLibrary}><Icon path={mdiImageMultipleOutline} size={15} />{t('le_image_library')}</button>
                {#if isLocal}
                  <button type="button" class="le-btn" onclick={pickFile}><Icon path={mdiFolderOpenOutline} size={15} />{t('le_image_file')}</button>
                {/if}
              </div>
              <label class="le-field">
                <span>{t('le_image_fit')}</span>
                <select class="le-input" value={it.image?.fit || 'contain'} onchange={(e) => { const v = e.currentTarget.value; update(null, (c) => (c.image = { ...(c.image || {}), fit: v })); }}>
                  <option value="contain">{t('le_fit_contain')}</option>
                  <option value="cover">{t('le_fit_cover')}</option>
                </select>
              </label>
            {:else if it.type === 'ticker'}
              <label class="le-field">
                <span>{t('le_ticker_speed')} ({it.ticker?.speed ?? 8})</span>
                <input type="range" min="1" max="30" step="1" value={it.ticker?.speed ?? 8}
                  oninput={(e) => { const v = num(e); update('speed', (c) => (c.ticker = { ...(c.ticker || {}), speed: v })); }} />
              </label>
              <label class="le-check">
                <input type="checkbox" checked={it.ticker?.loop !== false} onchange={(e) => { const v = e.currentTarget.checked; update(null, (c) => (c.ticker = { ...(c.ticker || {}), loop: v })); }} />
                <span>{t('le_ticker_loop')}</span>
              </label>
            {/if}
          </section>

          <section class="le-group">
            <h4>{t('le_style')}</h4>
            {#if it.type !== 'image'}
              <div class="le-pair">
                <label class="le-field">
                  <span>{t('le_font_size')}</span>
                  <input class="le-input" type="number" min="0.5" max="50" step="0.5" value={it.style.font_size}
                    onchange={(e) => { const v = num(e); update(null, (c) => (c.style.font_size = v)); }} />
                </label>
                <label class="le-field">
                  <span>{t('le_color')}</span>
                  <input class="le-color" type="color" value={hex6(it.style.color)}
                    oninput={(e) => { const v = e.currentTarget.value; update('color', (c) => (c.style.color = v)); }} />
                </label>
              </div>
              <div class="le-pair">
                <label class="le-field">
                  <span>{t('le_weight')}</span>
                  <select class="le-input" value={String(it.style.weight)} onchange={(e) => { const v = num(e); update(null, (c) => (c.style.weight = v)); }}>
                    <option value="400">{t('le_weight_400')}</option>
                    <option value="600">{t('le_weight_600')}</option>
                    <option value="700">{t('le_weight_700')}</option>
                    <option value="800">{t('le_weight_800')}</option>
                  </select>
                </label>
                <div class="le-field">
                  <span>{t('le_align')}</span>
                  <div class="le-seg" role="group" aria-label={t('le_align')}>
                    {#each [['left', mdiFormatAlignLeft], ['center', mdiFormatAlignCenter], ['right', mdiFormatAlignRight]] as [a, icon] (a)}
                      <button type="button" class:on={it.style.align === a} aria-pressed={it.style.align === a} title={t(`le_align_${a}`)}
                        onclick={() => update(null, (c) => (c.style.align = a))}><Icon path={icon} size={15} /></button>
                    {/each}
                  </div>
                </div>
              </div>
            {/if}
            <div class="le-pair">
              <label class="le-field">
                <span>{t('le_background')}</span>
                <input class="le-color" type="color" value={hex6(it.style.background)}
                  oninput={(e) => { const v = e.currentTarget.value; update('bg', (c) => { c.style.background = v; if (!c.style.background_opacity) c.style.background_opacity = 0.6; }); }} />
              </label>
              <label class="le-field">
                <span>{t('le_bg_opacity')} ({Math.round(it.style.background_opacity * 100)}%)</span>
                <input type="range" min="0" max="1" step="0.05" value={it.style.background_opacity}
                  oninput={(e) => { const v = num(e); update('bg_opacity', (c) => (c.style.background_opacity = v)); }} />
              </label>
            </div>
            <div class="le-pair">
              <label class="le-field">
                <span>{t('le_padding')}</span>
                <input class="le-input" type="number" min="0" max="20" step="0.5" value={it.style.padding}
                  onchange={(e) => { const v = num(e); update(null, (c) => (c.style.padding = v)); }} />
              </label>
              <label class="le-field">
                <span>{t('le_radius')}</span>
                <input class="le-input" type="number" min="0" max="50" step="0.5" value={it.style.radius}
                  onchange={(e) => { const v = num(e); update(null, (c) => (c.style.radius = v)); }} />
              </label>
            </div>
            <label class="le-field">
              <span>{t('le_opacity')} ({Math.round(it.style.opacity * 100)}%)</span>
              <input type="range" min="0.05" max="1" step="0.05" value={it.style.opacity}
                oninput={(e) => { const v = num(e); update('opacity', (c) => (c.style.opacity = v)); }} />
            </label>
          </section>

          <section class="le-group">
            <h4>{t('le_position')}</h4>
            <div class="le-quad">
              {#each [['x', 'le_x'], ['y', 'le_y'], ['w', 'le_w'], ['h', 'le_h']] as [k, label] (k)}
                <label class="le-field">
                  <span>{t(label)}</span>
                  <input class="le-input" type="number" min="0" max="100" step="0.5" value={it[k]}
                    onchange={(e) => { const v = num(e); update(null, (c) => (c[k] = v)); }} />
                </label>
              {/each}
            </div>
          </section>
        {/if}
      </aside>
    </div>

    <footer class="le-foot">
      {#if error}<span class="le-error" role="alert">{error}</span>{/if}
      <span class="le-spacer"></span>
      <button type="button" class="le-btn" onclick={close}>{t('cancel')}</button>
      <button type="button" class="le-btn primary" data-save disabled={saving || !loaded || (mode === 'slide' && !ref)} onclick={save}>
        {saving ? t('le_saving') : t('save')}
      </button>
    </footer>

    {#if imgPicker}
      <!-- svelte-ignore a11y_click_events_have_key_events a11y_no_static_element_interactions -->
      <div class="le-picker-back" onclick={() => (imgPicker = null)}>
        <div class="le-picker" role="dialog" tabindex="-1" aria-label={t('le_image_pick_title')} onclick={(e) => e.stopPropagation()}>
          <header class="le-head">
            <strong>{t('le_image_pick_title')}</strong>
            <button type="button" class="le-x" aria-label={t('close')} onclick={() => (imgPicker = null)}><Icon path={mdiClose} size={18} /></button>
          </header>
          <div class="le-pics">
            {#if imgPicker.loading}
              <p class="le-note">…</p>
            {:else if imgPicker.error}
              <p class="le-error">{imgPicker.error}</p>
            {:else if !imgPicker.items.length}
              <p class="le-note">{t('le_image_empty')}</p>
            {:else}
              {#each imgPicker.items as pic (pic.id)}
                <button type="button" class="le-pic" title={pic.path} onclick={() => choosePicture(pic.path)}>
                  <img src={`/api/images/${pic.id}/thumb?w=160`} alt="" loading="lazy" decoding="async" draggable="false" />
                  <span>{pic.name}</span>
                </button>
              {/each}
            {/if}
          </div>
        </div>
      </div>
    {/if}
  </div>
</div>

<style>
  .le-backdrop {
    position: fixed;
    inset: 0;
    z-index: 80;
    background: rgba(0, 0, 0, 0.72);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 10px;
  }
  .le-window {
    position: relative;
    width: min(1220px, 100%);
    max-height: 100%;
    display: flex;
    flex-direction: column;
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    overflow: hidden;
    outline: none;
    color: var(--text);
  }
  .le-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 8px 12px;
    background: var(--panel-2);
    border-bottom: 1px solid var(--border);
    font-size: var(--text-md);
  }
  .le-title {
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .le-x {
    background: transparent;
    border: none;
    color: var(--muted);
    display: inline-flex;
    padding: 2px;
    border-radius: var(--r-sm);
  }
  .le-x:hover {
    color: var(--text-1);
    background: var(--bg);
  }
  .le-toolbar {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px;
    padding: 6px 10px;
    border-bottom: 1px solid var(--border);
  }
  .le-tool-label {
    font-size: var(--text-xs);
    font-weight: 600;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    color: var(--muted);
    margin-right: 4px;
  }
  .le-tool {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    background: var(--panel-2);
    border: 1px solid var(--border);
    border-radius: var(--r-sm);
    padding: 4px 9px;
    font-size: var(--text-sm);
    font-weight: 600;
  }
  .le-tool.icon {
    padding: 4px 6px;
  }
  .le-tool:hover:not(:disabled) {
    background: var(--surface-3);
    border-color: var(--line-strong);
  }
  .le-tool.danger:hover:not(:disabled) {
    background: var(--live);
    border-color: var(--live);
    color: #fff;
  }
  .le-tool:disabled {
    opacity: 0.4;
    cursor: not-allowed;
  }
  .le-sep {
    width: 1px;
    height: 20px;
    background: var(--border);
    margin: 0 4px;
  }
  .le-body {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 300px;
  }
  .le-stage-col {
    min-width: 0;
    padding: 10px;
    background: var(--bg);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .le-canvas {
    position: relative;
    /* As wide as the column, but never so tall that the window scrolls: stays 16:9. */
    width: min(100%, calc((100vh - 230px) * 16 / 9));
    aspect-ratio: 16 / 9;
    margin: 0 auto;
    border-radius: var(--r-xs);
    overflow: hidden;
    border: 1px solid var(--border);
  }
  .le-canvas :global(.canvas-wrapper) {
    position: absolute;
    inset: 0;
  }
  .le-layer {
    position: absolute;
    inset: 0;
    touch-action: none;
    user-select: none;
  }
  .le-hit {
    position: absolute;
    box-sizing: border-box;
    outline: 1px dashed rgba(255, 255, 255, 0.45);
    box-shadow: 0 0 0 1px rgba(0, 0, 0, 0.35);
    cursor: move;
    touch-action: none;
  }
  .le-hit.sel {
    outline: 1px solid var(--accent-2);
    z-index: 2;
  }
  .le-empty-pic {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    text-align: center;
    font-size: var(--text-xs);
    color: var(--text-1);
    background: rgba(15, 23, 42, 0.6);
    pointer-events: none;
  }
  .le-handle {
    position: absolute;
    width: 10px;
    height: 10px;
    background: #fff;
    border: 1px solid var(--accent);
    border-radius: 2px;
    transform: translate(-50%, -50%);
    touch-action: none;
  }
  @media (pointer: coarse) {
    .le-handle {
      width: 22px;
      height: 22px;
      border-radius: 50%;
    }
  }
  .h-nw { left: 0; top: 0; cursor: nwse-resize; }
  .h-n { left: 50%; top: 0; cursor: ns-resize; }
  .h-ne { left: 100%; top: 0; cursor: nesw-resize; }
  .h-e { left: 100%; top: 50%; cursor: ew-resize; }
  .h-se { left: 100%; top: 100%; cursor: nwse-resize; }
  .h-s { left: 50%; top: 100%; cursor: ns-resize; }
  .h-sw { left: 0; top: 100%; cursor: nesw-resize; }
  .h-w { left: 0; top: 50%; cursor: ew-resize; }
  .le-guide {
    position: absolute;
    pointer-events: none;
    background: #f472b6;
    z-index: 3;
  }
  .le-guide.x {
    top: 0;
    bottom: 0;
    width: 1px;
  }
  .le-guide.y {
    left: 0;
    right: 0;
    height: 1px;
  }
  .le-hint {
    margin: 0;
    font-size: var(--text-xs);
    color: var(--muted);
    text-align: center;
  }
  .le-props {
    border-left: 1px solid var(--border);
    overflow-y: auto;
    min-height: 0;
    max-height: calc(100vh - 150px);
    padding: 8px 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    font-size: var(--text-sm);
  }
  .le-group {
    display: flex;
    flex-direction: column;
    gap: 7px;
    padding-bottom: 10px;
    border-bottom: 1px solid var(--border);
  }
  .le-group:last-child {
    border-bottom: none;
  }
  .le-group h4 {
    margin: 0;
    font-size: var(--text-xs);
    font-weight: 600;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    color: var(--muted);
  }
  .le-field {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }
  .le-field > span {
    font-size: var(--text-xs);
    color: var(--muted);
  }
  .le-input {
    width: 100%;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--r-sm);
    padding: 5px 7px;
    font-size: var(--text-sm);
    outline: none;
  }
  .le-input:focus {
    border-color: var(--accent);
  }
  textarea.le-input {
    resize: vertical;
    font-family: inherit;
  }
  .le-color {
    width: 100%;
    height: 30px;
    padding: 1px 2px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--r-sm);
  }
  .le-pair {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }
  .le-quad {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 6px;
  }
  .le-check {
    display: flex;
    align-items: flex-start;
    gap: 7px;
    line-height: 1.3;
  }
  .le-radio {
    border: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .le-radio legend {
    font-size: var(--text-xs);
    color: var(--muted);
    margin-bottom: 2px;
    padding: 0;
  }
  .le-seg {
    display: flex;
    border: 1px solid var(--border);
    border-radius: var(--r-sm);
    overflow: hidden;
  }
  .le-seg button {
    flex: 1;
    background: var(--bg);
    border: none;
    padding: 4px 0;
    color: var(--muted);
    display: inline-flex;
    justify-content: center;
  }
  .le-seg button + button {
    border-left: 1px solid var(--border);
  }
  .le-seg button.on {
    background: var(--accent-tint);
    color: var(--accent-hover);
  }
  .le-row {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .le-note {
    margin: 0;
    color: var(--muted);
    line-height: 1.4;
  }
  .le-note.small {
    font-size: var(--text-xs);
    margin-top: -3px;
  }
  .pic-name {
    word-break: break-all;
  }
  .le-btn {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    background: var(--panel-2);
    border: 1px solid var(--border);
    border-radius: var(--r-sm);
    padding: 5px 12px;
    font-size: var(--text-sm);
    font-weight: 600;
  }
  .le-btn:hover:not(:disabled) {
    background: var(--surface-3);
    border-color: var(--line-strong);
  }
  .le-btn:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
  .le-btn.primary {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--on-accent);
  }
  .le-btn.primary:hover:not(:disabled) {
    background: var(--accent-hover);
  }
  .le-foot {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 12px;
    background: var(--panel-2);
    border-top: 1px solid var(--border);
  }
  .le-spacer {
    flex: 1;
  }
  .le-error {
    color: #f87171;
    font-size: var(--text-sm);
  }
  .le-picker-back {
    position: absolute;
    inset: 0;
    z-index: 5;
    background: rgba(0, 0, 0, 0.6);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 20px;
  }
  .le-picker {
    width: min(720px, 100%);
    max-height: 100%;
    display: flex;
    flex-direction: column;
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    overflow: hidden;
  }
  .le-pics {
    overflow-y: auto;
    padding: 10px;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(120px, 1fr));
    gap: 8px;
  }
  .le-pic {
    display: flex;
    flex-direction: column;
    gap: 4px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--r-sm);
    padding: 4px;
    font-size: var(--text-xs);
    color: var(--muted);
    text-align: left;
  }
  .le-pic:hover {
    border-color: var(--accent);
    color: var(--text);
  }
  .le-pic img {
    width: 100%;
    aspect-ratio: 16 / 9;
    object-fit: contain;
    background: #000;
    border-radius: var(--r-xs);
  }
  .le-pic span {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
