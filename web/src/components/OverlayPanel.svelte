<script>
  // The console's overlay list: each overlay switched on and off live (several may be on),
  // edited in the layout editor, duplicated or deleted, and new ones made. Overlays are
  // independent of the slides: Clear keeps them up, Black hides them with everything else.
  // Classic shows it under Themes; Show shows it compact in the right column.
  import { mdiContentCopy, mdiDeleteOutline, mdiDotsVertical, mdiLayersOutline, mdiMonitorMultiple, mdiPencilOutline, mdiPlus, mdiTimerSandComplete } from '@mdi/js';
  import Icon from './Icon.svelte';
  import { overlaysApi } from '../lib/overlaysApi.js';
  import { OUTPUTS_CHANGED, outputsApi } from '../lib/outputsApi.js';
  import { PROP_TEMPLATES, propFromTemplate, targetNames } from '../lib/props.js';
  import { snapshot } from '../lib/ws.js';
  import { newId, normalizeOverlay } from '../lib/layoutItems.js';
  import { tr } from '../lib/i18n.js';

  let {
    lang = 'en',
    compact = false,
    /** Ids of the overlays that are on (from the state snapshot). */
    active = [],
    /** The library's version in the snapshot: the list is reloaded when it changes. */
    libraryVersion = 0,
    onEdit = () => {},
    onNew = () => {}
  } = $props();
  const t = (k) => tr(lang, k);

  let overlays = $state([]);
  let err = $state('');
  let busy = $state(null);
  let menuFor = $state(null);
  let activeSet = $derived(new Set(active || []));

  $effect(() => {
    void libraryVersion;
    load();
  });

  // Named outputs (src/outputs.rs) and which of them each overlay shows on. With only the
  // projector there is nothing to choose and the panel looks as it always did.
  let outputs = $state([]);
  let targets = $state({});
  async function loadOutputs() {
    try {
      const r = await outputsApi.list();
      // The projector has no stored name: "Projector" in the operator's language.
      outputs = (r.outputs || []).map((o) => ({ ...o, name: o.name || (o.id === 'main' ? t('out_projector') : o.id) }));
      targets = r.prop_targets || {};
    } catch {
      outputs = [];
    }
  }
  // Reloaded when another console (or Settings) changes them.
  let outputsVersion = $derived($snapshot?.outputs_version ?? 0);
  $effect(() => {
    void outputsVersion;
    loadOutputs();
  });
  $effect(() => {
    window.addEventListener(OUTPUTS_CHANGED, loadOutputs);
    return () => window.removeEventListener(OUTPUTS_CHANGED, loadOutputs);
  });

  function shownOn(o, outputId) {
    const ids = targets[o.id];
    return !ids?.length || ids.includes(outputId);
  }

  function toggleOutput(o, outputId) {
    const now = outputs.filter((x) => shownOn(o, x.id)).map((x) => x.id);
    const next = now.includes(outputId) ? now.filter((id) => id !== outputId) : [...now, outputId];
    // Never none: the last one stays (unticking everything would mean nowhere).
    if (!next.length) return;
    run(o.id, async () => {
      const r = await outputsApi.setTargets(o.id, next.length === outputs.length ? [] : next);
      targets = r.prop_targets || {};
    });
  }

  function fromTemplate(kind) {
    menuFor = null;
    if (kind === 'blank') return makeNew();
    onNew(propFromTemplate(kind, t, overlays.map((o) => o.name)));
  }

  async function load() {
    try {
      overlays = (await overlaysApi.list()).overlays || [];
      err = '';
    } catch (e) {
      err = t('ov_load_error').replace('{msg}', e.message);
    }
  }

  async function run(id, fn) {
    busy = id;
    try {
      await fn();
      err = '';
    } catch (e) {
      err = t('le_error').replace('{msg}', e.message);
    } finally {
      busy = null;
    }
  }

  const toggle = (o) => run(o.id, () => overlaysApi.setActive(o.id, !activeSet.has(o.id)));
  const allOff = () => run('*', () => overlaysApi.allOff());

  function makeNew() {
    const n = overlays.length + 1;
    onNew({ id: newId('o'), name: t('ov_new_name').replace('{n}', String(n)), items: [], obs: false, hide_when_done: false });
  }

  function duplicate(o) {
    menuFor = null;
    const copy = normalizeOverlay({
      ...o,
      id: newId('o'),
      name: t('ov_copy_name').replace('{name}', o.name || t('ov_unnamed')),
      items: (o.items || []).map((i) => ({ ...i, id: newId() }))
    });
    run(o.id, async () => {
      await overlaysApi.save(copy);
      await load();
    });
  }

  function remove(o) {
    menuFor = null;
    if (!confirm(t('ov_delete_confirm').replace('{name}', o.name || t('ov_unnamed')))) return;
    run(o.id, async () => {
      await overlaysApi.remove(o.id);
      await load();
    });
  }

  // The ⋯ menu is drawn fixed on the page, next to its button, so the list's scrolling and the
  // panel's clipping can't cut it off (the bottom overlay, the compact panel in Show). It opens
  // below the button, or above it near the bottom of the window, and closes on a click
  // elsewhere, Escape, scrolling or resizing.
  let menuAnchor = null; // the ⋯ button's rectangle when it was clicked
  let menuBtn = null;
  let menuEl = null;
  function openMenu(e, o) {
    e.stopPropagation();
    // o: an overlay (its ⋯ menu) or a menu's own key ('+new').
    const key = typeof o === 'string' ? o : o.id;
    if (menuFor === key) {
      menuFor = null;
      return;
    }
    menuBtn = e.currentTarget;
    menuAnchor = menuBtn.getBoundingClientRect();
    menuFor = key;
  }
  function placeMenu(node) {
    menuEl = node;
    const a = menuAnchor;
    if (!a) return;
    const gap = 4;
    const edge = 8;
    const w = node.offsetWidth;
    const h = node.offsetHeight;
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const left = Math.max(edge, Math.min(a.right - w, vw - w - edge));
    let top = a.bottom + gap;
    if (top + h > vh - edge) top = Math.max(edge, a.top - gap - h);
    node.style.left = `${Math.round(left)}px`;
    node.style.top = `${Math.round(top)}px`;
  }
  $effect(() => {
    if (menuFor == null) return;
    const close = () => (menuFor = null);
    // Its own button toggles it on click; anything else outside closes it.
    const onDown = (e) => {
      if (!menuEl?.contains(e.target) && !menuBtn?.contains(e.target)) close();
    };
    // Capture, ahead of the console's own keys: Escape here only closes the menu.
    const onKey = (e) => {
      if (e.key !== 'Escape') return;
      e.preventDefault();
      e.stopPropagation();
      close();
    };
    window.addEventListener('pointerdown', onDown, true);
    window.addEventListener('keydown', onKey, true);
    window.addEventListener('scroll', close, true);
    window.addEventListener('resize', close);
    return () => {
      window.removeEventListener('pointerdown', onDown, true);
      window.removeEventListener('keydown', onKey, true);
      window.removeEventListener('scroll', close, true);
      window.removeEventListener('resize', close);
    };
  });

  function summary(o) {
    const n = o.items?.length ?? 0;
    return n === 1 ? t('ov_items_one') : t('ov_items_many').replace('{n}', String(n));
  }
</script>

<div class="ov-panel" class:compact>
  <div class="ov-head">
    <strong class="ov-title" title={t('ov_hint')}>
      <Icon path={mdiLayersOutline} size={15} />
      {t('ov_title')}
      {#if activeSet.size}<span class="ov-count">{activeSet.size}</span>{/if}
    </strong>
    <div class="ov-tools">
      {#if activeSet.size}
        <button type="button" class="ov-btn" disabled={busy === '*'} onclick={allOff} title={t('ov_all_off_hint')}>{t('ov_all_off')}</button>
      {/if}
      <button
        type="button"
        class="ov-icon"
        title={t('ov_new')}
        aria-label={t('ov_new')}
        aria-haspopup="menu"
        aria-expanded={menuFor === '+new'}
        data-new-overlay
        onclick={(e) => openMenu(e, '+new')}
      >
        <Icon path={mdiPlus} size={16} />
      </button>
      {#if menuFor === '+new'}
        <div class="ov-menu" role="menu" aria-label={t('ov_new_menu')} {@attach placeMenu}>
          {#each PROP_TEMPLATES as kind (kind)}
            <button type="button" role="menuitem" data-template={kind} onclick={(e) => { e.stopPropagation(); fromTemplate(kind); }}>
              {t(`prop_tpl_${kind}`)}
            </button>
          {/each}
        </div>
      {/if}
    </div>
  </div>

  <div class="ov-list">
    {#each overlays as o (o.id)}
      {@const on = activeSet.has(o.id)}
      <div class="ov-row" class:on data-overlay={o.id}>
        <button
          type="button"
          class="ov-switch"
          class:on
          role="switch"
          aria-checked={on}
          disabled={busy === o.id}
          title={on ? t('ov_toggle_off_hint') : t('ov_toggle_on_hint')}
          onclick={() => toggle(o)}
        ><span class="knob"></span></button>
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <span class="ov-name" title={t('ov_name_hint')} ondblclick={() => onEdit(o)}>
          <span class="ov-label">{o.name || t('ov_unnamed')}</span>
          {#if !compact}
            <span class="ov-sub">
              {summary(o)}
              {#if o.obs}<span class="ov-tag">OBS</span>{/if}
              {#if outputs.length > 1 && targetNames(targets[o.id], outputs)}
                {@const names = targetNames(targets[o.id], outputs).join(', ')}
                <span class="ov-tag ov-out-tag" title={t('ov_outputs_some').replace('{names}', names)}>
                  <Icon path={mdiMonitorMultiple} size={11} />{names}
                </span>
              {/if}
              {#if o.hide_when_done}<span class="ov-tag" title={t('le_overlay_hide_done')}><Icon path={mdiTimerSandComplete} size={11} /></span>{/if}
            </span>
          {/if}
        </span>
        <button type="button" class="ov-icon" title={t('ov_edit')} aria-label={t('ov_edit')} onclick={() => onEdit(o)}>
          <Icon path={mdiPencilOutline} size={15} />
        </button>
        <div class="ov-more">
          <button
            type="button"
            class="ov-icon ov-more-btn"
            title={t('ov_more')}
            aria-label={t('ov_more')}
            aria-haspopup="menu"
            aria-expanded={menuFor === o.id}
            onclick={(e) => openMenu(e, o)}
          ><Icon path={mdiDotsVertical} size={15} /></button>
          {#if menuFor === o.id}
            <div class="ov-menu" role="menu" data-menu-for={o.id} {@attach placeMenu}>
              <button type="button" role="menuitem" onclick={(e) => { e.stopPropagation(); menuFor = null; onEdit(o); }}>
                <Icon path={mdiPencilOutline} size={14} />{t('ov_edit')}
              </button>
              {#if outputs.length > 1}
                <button type="button" role="menuitem" data-outputs-for={o.id} onclick={(e) => { e.stopPropagation(); menuFor = `out:${o.id}`; }}>
                  <Icon path={mdiMonitorMultiple} size={14} />{t('ov_outputs')}…
                </button>
              {/if}
              <button type="button" role="menuitem" onclick={(e) => { e.stopPropagation(); duplicate(o); }}>
                <Icon path={mdiContentCopy} size={14} />{t('ov_duplicate')}
              </button>
              <button type="button" role="menuitem" class="danger" onclick={(e) => { e.stopPropagation(); remove(o); }}>
                <Icon path={mdiDeleteOutline} size={14} />{t('ov_delete')}
              </button>
            </div>
          {:else if menuFor === `out:${o.id}`}
            <div class="ov-menu ov-outputs" role="group" aria-label={t('ov_outputs_hint')} data-outputs-menu={o.id} {@attach placeMenu}>
              <div class="ov-menu-title">{t('ov_outputs_hint')}</div>
              {#each outputs as out (out.id)}
                {@const on = shownOn(o, out.id)}
                <label class="ov-check">
                  <input
                    type="checkbox"
                    checked={on}
                    disabled={busy === o.id || (on && outputs.filter((x) => shownOn(o, x.id)).length === 1)}
                    onchange={() => toggleOutput(o, out.id)}
                  />
                  <span>{out.name || out.id}</span>
                </label>
              {/each}
            </div>
          {/if}
        </div>
      </div>
    {:else}
      <div class="ov-empty">{t('ov_empty')}</div>
    {/each}
  </div>
  {#if err}<div class="ov-err" role="alert">{err}</div>{/if}
</div>

<style>
  .ov-panel {
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: var(--r-md);
    display: flex;
    flex-direction: column;
    min-height: 0;
    max-height: 32vh;
    overflow: hidden;
  }
  /* Show's right column: the overlays get what is left under the Next slide and their list
     scrolls; they never squeeze the Next card. At least the header and one row stay. */
  .ov-panel.compact {
    border-radius: 0;
    border: none;
    border-top: 1px solid var(--border);
    background: transparent;
    max-height: none;
    flex: 0 1 auto;
    min-height: 68px;
  }
  .ov-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    padding: 6px 8px 6px 12px;
    background: var(--panel-2);
    border-bottom: 1px solid var(--border);
    font-size: var(--text-md);
  }
  .compact .ov-head {
    background: transparent;
    border-bottom: none;
    padding: 6px 8px 2px;
    font-size: var(--text-xs);
    color: var(--muted);
  }
  .ov-title {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    white-space: nowrap;
  }
  .ov-count {
    background: var(--live);
    color: #fff;
    border-radius: var(--r-md);
    padding: 0 6px;
    font-size: var(--text-xs);
    line-height: 1.4;
  }
  .ov-tools {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .ov-list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 4px 6px 6px;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .ov-row {
    position: relative;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 3px 4px 3px 6px;
    border: 1px solid transparent;
    border-radius: var(--r-sm);
  }
  .ov-row:hover {
    background: var(--panel-2);
  }
  .ov-row.on {
    background: var(--live-tint);
    border-color: var(--live-line);
  }
  .ov-switch {
    flex-shrink: 0;
    width: 30px;
    height: 17px;
    border-radius: 9px;
    border: 1px solid var(--border);
    background: var(--bg);
    padding: 0;
    position: relative;
  }
  .ov-switch .knob {
    position: absolute;
    top: 2px;
    left: 2px;
    width: 11px;
    height: 11px;
    border-radius: 50%;
    background: var(--muted);
    transition: transform 120ms ease;
  }
  .ov-switch.on {
    background: var(--live);
    border-color: var(--live);
  }
  .ov-switch.on .knob {
    background: #fff;
    transform: translateX(13px);
  }
  .ov-switch:disabled {
    opacity: 0.6;
  }
  .ov-name {
    flex: 1;
    min-width: 0;
    padding: 3px 2px;
    cursor: default;
    user-select: none;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .ov-label {
    font-size: var(--text-md);
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .ov-sub {
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: var(--text-xs);
    color: var(--muted);
  }
  .ov-tag {
    display: inline-flex;
    align-items: center;
    border: 1px solid var(--border);
    border-radius: var(--r-xs);
    padding: 0 4px;
    font-size: var(--text-xs);
    font-weight: 600;
    line-height: 1.4;
  }
  .ov-icon {
    flex-shrink: 0;
    background: transparent;
    border: 1px solid transparent;
    border-radius: var(--r-sm);
    width: 26px;
    height: 26px;
    color: var(--muted);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 0;
  }
  .ov-icon:hover {
    background: var(--bg);
    border-color: var(--border);
    color: var(--text-1);
  }
  .ov-btn {
    background: var(--panel-2);
    border: 1px solid var(--border);
    border-radius: var(--r-sm);
    padding: 2px 8px;
    font-size: var(--text-xs);
    font-weight: 600;
    text-transform: none;
    letter-spacing: 0;
    color: var(--text);
  }
  .ov-btn:hover:not(:disabled) {
    background: var(--surface-3);
  }
  .ov-menu {
    position: fixed;
    left: 0;
    top: 0;
    z-index: 1000;
    min-width: 150px;
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    padding: 4px;
    box-shadow: var(--shadow-overlay);
    display: flex;
    flex-direction: column;
  }
  .ov-menu button {
    display: flex;
    align-items: center;
    gap: 8px;
    text-align: left;
    background: transparent;
    border: none;
    color: var(--text);
    padding: 6px 10px;
    border-radius: var(--r-xs);
    font-size: var(--text-sm);
  }
  .ov-menu button:hover {
    background: var(--surface-3);
    color: var(--text-1);
  }
  .ov-menu button.danger:hover {
    background: var(--live-tint);
  }
  .ov-menu-title {
    padding: 4px 8px 6px;
    font-size: var(--text-xs);
    color: var(--muted);
  }
  .ov-check {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 10px;
    font-size: var(--text-sm);
    border-radius: var(--r-xs);
    cursor: pointer;
  }
  .ov-check:hover {
    background: var(--surface-3);
  }
  .ov-out-tag {
    gap: 3px;
    font-weight: 600;
    max-width: 140px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ov-empty {
    padding: 8px 6px;
    font-size: var(--text-sm);
    color: var(--muted);
    line-height: 1.4;
  }
  .ov-err {
    padding: 4px 10px 6px;
    font-size: var(--text-xs);
    color: #f87171;
  }
</style>
