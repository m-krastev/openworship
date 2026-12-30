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
  import { tr, trCount } from '../lib/i18n.js';
  import { ask } from '../lib/ask.js';
  import Menu from '../lib/ui/Menu.svelte';
  import MenuItem from '../lib/ui/MenuItem.svelte';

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

  async function remove(o) {
    menuFor = null;
    if (!(await ask(t('ov_delete_confirm').replace('{name}', o.name || t('ov_unnamed')), t('ask_delete_overlay')))) return;
    run(o.id, async () => {
      await overlaysApi.remove(o.id);
      await load();
    });
  }

  // The ⋯ and + menus stand beside their button (lib/ui/Menu).
  let menuBtn = $state.raw(null);
  const closeMenu = () => (menuFor = null);
  function openMenu(e, o) {
    e.stopPropagation();
    // o: an overlay (its ⋯ menu) or a menu's own key ('+new').
    const key = typeof o === 'string' ? o : o.id;
    menuBtn = e.currentTarget;
    menuFor = menuFor === key ? null : key;
  }

  function summary(o) {
    const n = o.items?.length ?? 0;
    return trCount(lang, n, 'ov_items_one', 'ov_items_many');
  }
</script>

<div class="ov-panel" class:compact class:none={!overlays.length}>
  <div class="ov-head">
    <strong class="ov-title" title={t('ov_hint')}>
      <Icon path={mdiLayersOutline} size={16} />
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
        <Menu class="ov-menu" label={t('ov_new_menu')} anchor={menuBtn} align="end" onClose={closeMenu}>
          {#each PROP_TEMPLATES as kind (kind)}
            <MenuItem data-template={kind} onclick={(e) => { e.stopPropagation(); fromTemplate(kind); }}>
              {t(`prop_tpl_${kind}`)}
            </MenuItem>
          {/each}
        </Menu>
      {/if}
    </div>
  </div>

  {#if overlays.length}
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
                  <Icon path={mdiMonitorMultiple} size={16} />{names}
                </span>
              {/if}
              {#if o.hide_when_done}<span class="ov-tag" title={t('le_overlay_hide_done')}><Icon path={mdiTimerSandComplete} size={16} /></span>{/if}
            </span>
          {/if}
        </span>
        <button type="button" class="ov-icon" title={t('ov_edit')} aria-label={t('ov_edit')} onclick={() => onEdit(o)}>
          <Icon path={mdiPencilOutline} size={16} />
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
          ><Icon path={mdiDotsVertical} size={16} /></button>
          {#if menuFor === o.id}
            <Menu class="ov-menu" data-menu-for={o.id} anchor={menuBtn} align="end" onClose={closeMenu}>
              <MenuItem icon={mdiPencilOutline} onclick={(e) => { e.stopPropagation(); menuFor = null; onEdit(o); }}>{t('ov_edit')}</MenuItem>
              {#if outputs.length > 1}
                <MenuItem icon={mdiMonitorMultiple} data-outputs-for={o.id} onclick={(e) => { e.stopPropagation(); menuFor = `out:${o.id}`; }}>{t('ov_outputs')}…</MenuItem>
              {/if}
              <MenuItem icon={mdiContentCopy} onclick={(e) => { e.stopPropagation(); duplicate(o); }}>{t('ov_duplicate')}</MenuItem>
              <MenuItem icon={mdiDeleteOutline} danger onclick={(e) => { e.stopPropagation(); remove(o); }}>{t('ov_delete')}</MenuItem>
            </Menu>
          {:else if menuFor === `out:${o.id}`}
            <Menu class="ov-menu ov-outputs" role="group" label={t('ov_outputs_hint')} data-outputs-menu={o.id} anchor={menuBtn} align="end" onClose={closeMenu}>
              <div class="ow-menu-label">{t('ov_outputs_hint')}</div>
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
            </Menu>
          {/if}
        </div>
      </div>
    {/each}
  </div>
  {/if}
  {#if err}<div class="ov-err" role="alert">{err}</div>{/if}
</div>

<style>
  .ov-panel {
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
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
    border-top: 1px solid var(--line);
    background: transparent;
    max-height: none;
    flex: 0 1 auto;
    min-height: 72px;
  }
  /* No overlays yet: only the header, with its + button. */
  .ov-panel.none {
    min-height: 0;
    flex-shrink: 0;
  }
  .ov-panel.none .ov-head {
    border-bottom: none;
    padding-bottom: var(--sp-1);
  }
  .ov-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
    padding: var(--sp-1) var(--sp-2) var(--sp-1) var(--sp-3);
    min-height: 40px;
    border-bottom: 1px solid var(--line);
    font-size: var(--text-md);
  }
  .compact .ov-head {
    border-bottom: none;
    padding: 0 var(--sp-2) 0 var(--sp-3);
    font-size: var(--text-xs);
    color: var(--text-2);
  }
  .ov-title {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    white-space: nowrap;
  }
  .ov-count {
    background: var(--live);
    color: var(--text-1);
    border-radius: var(--r-md);
    padding: 0 var(--sp-2);
    font-size: var(--text-xs);
    line-height: var(--lh-xs);
  }
  .ov-tools {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
  }
  .ov-list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: var(--sp-1) var(--sp-2) var(--sp-1);
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
  }
  .ov-row {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-1) var(--sp-1) var(--sp-1) var(--sp-2);
    border: 1px solid transparent;
    border-radius: var(--r-sm);
  }
  .ov-row:hover {
    background: var(--hover);
  }
  .ov-row.on {
    background: var(--live-tint);
    border-color: var(--live-line);
  }
  .ov-switch {
    flex-shrink: 0;
    width: 32px;
    height: 16px;
    border-radius: var(--r-md);
    border: 1px solid var(--line-strong);
    background: var(--bg);
    padding: 0;
    position: relative;
  }
  .ov-switch .knob {
    position: absolute;
    top: 2px;
    left: 2px;
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: var(--text-2);
    transition: transform 120ms ease;
  }
  .ov-switch.on {
    background: var(--live);
    border-color: var(--live);
  }
  .ov-switch.on .knob {
    background: var(--text-1);
    transform: translateX(16px);
  }
  .ov-switch:disabled {
    opacity: 0.6;
  }
  .ov-name {
    flex: 1;
    min-width: 0;
    padding: var(--sp-1) var(--sp-1);
    cursor: default;
    user-select: none;
    display: flex;
    flex-direction: column;
    gap: 0;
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
    gap: var(--sp-1);
    font-size: var(--text-xs);
    color: var(--text-2);
  }
  .ov-tag {
    display: inline-flex;
    align-items: center;
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    padding: 0 var(--sp-1);
    font-size: var(--text-xs);
    font-weight: 600;
    line-height: var(--lh-xs);
  }
  .ov-icon {
    flex-shrink: 0;
    background: transparent;
    border: 1px solid transparent;
    border-radius: var(--r-sm);
    width: 24px;
    height: 24px;
    color: var(--text-2);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 0;
  }
  .ov-icon:hover {
    background: var(--hover);
    color: var(--text-1);
  }
  .ov-btn {
    background: var(--surface-3);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    padding: var(--sp-1) var(--sp-2);
    font-size: var(--text-xs);
    font-weight: 600;
    color: var(--text-1);
  }
  .ov-btn:hover:not(:disabled) {
    background: var(--surface-3);
  }
  .ov-check {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-1) var(--sp-3);
    font-size: var(--text-md);
    border-radius: var(--r-sm);
    cursor: pointer;
  }
  .ov-check:hover {
    background: var(--hover);
  }
  .ov-out-tag {
    gap: var(--sp-1);
    font-weight: 600;
    max-width: 140px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ov-err {
    padding: var(--sp-1) var(--sp-3) var(--sp-1);
    font-size: var(--text-xs);
    color: var(--live-text);
  }
</style>
