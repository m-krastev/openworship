<script>
  // Settings → Configure Shortcuts…, after OpenLP's shortcut dialog (shortcutlistform.py): actions
  // grouped by category, a primary and an alternate key each, click a key and press the new one,
  // a warning naming the other action when a key is taken, reset one action or all of them.
  // Changes apply on OK, for every console (they are saved in the app settings).
  import { api } from '../lib/api.js';
  import { tr } from '../lib/i18n.js';
  import {
    SHORTCUT_ACTIONS,
    SHORTCUT_CATEGORIES,
    actionById,
    comboFromEvent,
    customisedBindings,
    effectiveBindings,
    findClash,
    formatCombo,
    isBrowserReserved
  } from '../lib/shortcuts.js';
  import Icon from './Icon.svelte';
  import * as icons from '../lib/icons.js';

  let { open = false, currentSettings = null, lang = 'en', onClose = () => {} } = $props();

  const t = (k) => tr(lang, k);

  let draft = $state({});
  let capturing = $state(null); // { id, slot }
  let pending = $state(null); // { id, slot, combo, clashId, clashSlot } waiting for "assign anyway"
  let warning = $state('');
  let saving = $state(false);
  let wasOpen = false;
  let capturedAt = 0;

  // Load the saved keys each time the dialog opens (not on every settings change while open).
  $effect(() => {
    if (open && !wasOpen) {
      draft = effectiveBindings(currentSettings?.shortcuts);
      capturing = null;
      pending = null;
      warning = '';
    }
    wasOpen = open;
  });

  const groups = SHORTCUT_CATEGORIES.map((c) => ({ ...c, actions: SHORTCUT_ACTIONS.filter((a) => a.cat === c.id) }));

  function actionLabel(a) {
    const s = t(a.label);
    return a.labelArg ? s.replace('{n}', a.labelArg) : s;
  }

  function keyAt(id, slot) {
    return (draft[id] || ['', ''])[slot] || '';
  }

  function isCapturing(id, slot) {
    return !!capturing && capturing.id === id && capturing.slot === slot;
  }

  function isDefault(a) {
    const k = draft[a.id] || ['', ''];
    return k[0] === a.keys[0] && k[1] === a.keys[1];
  }

  function defaultText(a) {
    const keys = a.keys.filter(Boolean).map((k) => formatCombo(k));
    return keys.length ? keys.join(', ') : t('sc_none');
  }

  function setKey(id, slot, combo) {
    const keys = [...(draft[id] || ['', ''])];
    keys[slot] = combo;
    // Like OpenLP: an alternate without a primary moves up to primary.
    if (!keys[0] && keys[1]) {
      keys[0] = keys[1];
      keys[1] = '';
    }
    draft = { ...draft, [id]: keys };
  }

  function startCapture(e, id, slot) {
    // Space presses a focused button on key-up, just after it was captured: ignore that click.
    if (e.detail === 0 && Date.now() - capturedAt < 600) return;
    pending = null;
    warning = '';
    capturing = capturing && capturing.id === id && capturing.slot === slot ? null : { id, slot };
  }

  function onCaptureKey(e, id, slot) {
    if (!capturing || capturing.id !== id || capturing.slot !== slot) return;
    // Keep the key away from the console's own shortcuts while it is being captured.
    e.stopPropagation();
    if (e.key === 'Tab' && !e.ctrlKey && !e.metaKey && !e.altKey) {
      capturing = null; // Tab moves on, as everywhere else
      return;
    }
    e.preventDefault();
    const combo = comboFromEvent(e);
    if (!combo) return; // a bare Shift/Ctrl/Alt: wait for the actual key
    capturing = null;
    capturedAt = Date.now();
    if (isBrowserReserved(combo)) {
      warning = t('sc_reserved').replace('{key}', formatCombo(combo));
      return;
    }
    if ((draft[id] || [])[slot] === combo) return;
    const clash = findClash(draft, combo, id, slot);
    if (clash) {
      const other = actionById(clash.action.id);
      warning = t('sc_duplicate').replace('{key}', formatCombo(combo)).replace('{action}', actionLabel(other));
      pending = clash.action.id === id ? null : { id, slot, combo, clashId: clash.action.id, clashSlot: clash.slot };
      return;
    }
    setKey(id, slot, combo);
  }

  function assignAnyway() {
    if (!pending) return;
    const { id, slot, combo, clashId, clashSlot } = pending;
    setKey(clashId, clashSlot, '');
    setKey(id, slot, combo);
    pending = null;
    warning = '';
  }

  function clearKey(id, slot) {
    pending = null;
    warning = '';
    setKey(id, slot, '');
  }

  function resetAction(a) {
    pending = null;
    warning = '';
    // The default keys may be in use elsewhere by now: say so instead of creating a clash.
    for (let slot = 0; slot < 2; slot++) {
      const k = a.keys[slot];
      const clash = k ? findClash(draft, k, a.id, slot) : null;
      if (clash && clash.action.id !== a.id) {
        warning = t('sc_duplicate').replace('{key}', formatCombo(k)).replace('{action}', actionLabel(clash.action));
        return;
      }
    }
    draft = { ...draft, [a.id]: [...a.keys] };
  }

  function resetAll() {
    if (!confirm(t('sc_restore_all_confirm'))) return;
    draft = effectiveBindings({});
    pending = null;
    warning = '';
    capturing = null;
  }

  async function save() {
    saving = true;
    try {
      // Use the latest settings, so nothing changed meanwhile on another console is lost.
      const latest = await api.getSettings().catch(() => currentSettings);
      await api.saveSettings({ ...latest, shortcuts: customisedBindings(draft) });
      onClose();
    } catch (e) {
      warning = t('error_msg').replace('{msg}', e.message);
    } finally {
      saving = false;
    }
  }
</script>

{#if open}
  <!-- svelte-ignore a11y_click_events_have_key_events a11y_no_static_element_interactions -->
  <!-- Clicking outside doesn't close: changes would be lost. Use Cancel / ×. -->
  <div class="dlg-backdrop">
    <div class="dlg-window" role="dialog" aria-modal="true" aria-labelledby="sc-title">
      <header class="dlg-header">
        <strong id="sc-title">{t('sc_title')}</strong>
        <button class="dlg-close" onclick={onClose} aria-label={t('cancel')}>×</button>
      </header>

      <p class="sc-hint">{t('sc_hint')}</p>

      <div class="sc-table" role="table">
        <div class="sc-row sc-head" role="row">
          <span role="columnheader">{t('sc_action')}</span>
          <span role="columnheader">{t('sc_shortcut')}</span>
          <span role="columnheader">{t('sc_alternate')}</span>
          <span></span>
        </div>
        {#each groups as g (g.id)}
          <div class="sc-cat" role="row">{t(g.label)}</div>
          {#each g.actions as a (a.id)}
            <div class="sc-row" class:custom={!isDefault(a)} role="row" data-action={a.id}>
              <span class="sc-name" role="cell">
                {actionLabel(a)}
                {#if !isDefault(a)}<small class="sc-default">{t('sc_default')}: {defaultText(a)}</small>{/if}
              </span>
              {#each [0, 1] as slot}
                <span class="sc-cell" role="cell">
                  <button
                    class="sc-key"
                    class:capturing={isCapturing(a.id, slot)}
                    class:empty={!keyAt(a.id, slot)}
                    data-slot={slot}
                    title={t('sc_capture_hint')}
                    onclick={(e) => startCapture(e, a.id, slot)}
                    onkeydown={(e) => onCaptureKey(e, a.id, slot)}
                    onblur={() => { if (isCapturing(a.id, slot)) capturing = null; }}
                  >
                    {#if isCapturing(a.id, slot)}{t('sc_press_key')}{:else}{keyAt(a.id, slot) ? formatCombo(keyAt(a.id, slot)) : '—'}{/if}
                  </button>
                  <!-- Always there (hidden when unused) so every key box has the same width. -->
                  <button
                    class="sc-clear"
                    class:unused={!keyAt(a.id, slot) || isCapturing(a.id, slot)}
                    tabindex={keyAt(a.id, slot) ? 0 : -1}
                    title={t('sc_clear')}
                    aria-label={t('sc_clear')}
                    onclick={() => clearKey(a.id, slot)}>×</button>
                </span>
              {/each}
              <span class="sc-reset-cell" role="cell">
                {#if !isDefault(a)}
                  <button class="sc-reset" title={`${t('sc_restore_one')} (${defaultText(a)})`} aria-label={t('sc_restore_one')} onclick={() => resetAction(a)}>
                    <Icon path={icons.mdiUndo} size={15} />
                  </button>
                {/if}
              </span>
            </div>
          {/each}
        {/each}
      </div>

      {#if warning}
        <div class="sc-warning" role="alert">
          <span>{warning}</span>
          {#if pending}
            <button class="btn-sm" onclick={assignAnyway}>{t('sc_assign_anyway')}</button>
          {/if}
          <button class="btn-sm" onclick={() => { warning = ''; pending = null; }}>{t('ok')}</button>
        </div>
      {/if}

      <footer class="dlg-footer">
        <button class="btn-sm" onclick={resetAll}>{t('sc_restore_all')}</button>
        <div class="dlg-btns">
          <button class="btn-sm" onclick={onClose}>{t('cancel')}</button>
          <button class="btn-sm primary" disabled={saving} onclick={save}>{t('ok')}</button>
        </div>
      </footer>
    </div>
  </div>
{/if}

<style>
  .dlg-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.68);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 80;
    padding: 16px;
  }

  .dlg-window {
    width: min(720px, 100%);
    height: min(640px, 92vh);
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-md);
    display: flex;
    flex-direction: column;
    overflow: hidden;
    box-shadow: var(--shadow-overlay);
  }

  .dlg-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 10px 14px;
    background: var(--surface-2);
    border-bottom: 1px solid var(--line-strong);
    font-size: var(--text-md);
  }

  .dlg-close {
    background: transparent;
    border: none;
    color: var(--text-2);
    font-size: 1.2rem;
    padding: 0 6px;
  }
  .dlg-close:hover {
    color: var(--text-1);
  }

  .sc-hint {
    margin: 0;
    padding: 8px 14px;
    font-size: var(--text-sm);
    color: var(--text-2);
    border-bottom: 1px solid var(--line);
  }

  .sc-table {
    flex: 1;
    overflow-y: auto;
    min-height: 0;
    padding: 0 8px 8px;
    font-size: var(--text-sm);
  }

  .sc-row {
    display: grid;
    grid-template-columns: 1fr 150px 150px 30px;
    gap: 6px;
    align-items: center;
    padding: 3px 6px;
    border-radius: var(--r-xs);
  }
  .sc-row:nth-child(even):not(.sc-head) {
    background: var(--bg);
  }
  .sc-row.custom .sc-name {
    color: #fde68a;
  }

  .sc-head {
    position: sticky;
    top: 0;
    z-index: 1;
    background: var(--surface-1);
    color: var(--text-2);
    font-size: var(--text-xs);
    font-weight: 600;
    padding-top: 8px;
    padding-bottom: 6px;
    border-bottom: 1px solid var(--line);
  }

  .sc-cat {
    margin: 10px 0 2px;
    padding: 0 6px 3px;
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--text-1);
    border-bottom: 1px solid var(--line);
  }

  .sc-name {
    color: var(--text-1);
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .sc-default {
    color: var(--text-2);
    font-size: var(--text-xs);
  }

  .sc-cell {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  .sc-key {
    flex: 1;
    min-width: 0;
    background: var(--bg);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    padding: 4px 8px;
    font-size: var(--text-sm);
    color: var(--text-1);
    text-align: left;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .sc-key:hover {
    border-color: var(--line-strong);
  }
  .sc-key.empty {
    color: var(--text-3);
  }
  .sc-key.capturing {
    border-color: var(--accent);
    background: var(--accent-tint);
    color: var(--accent-hover);
  }

  .sc-clear,
  .sc-reset {
    background: transparent;
    border: none;
    color: var(--text-2);
    padding: 2px 4px;
    font-size: var(--text-lyric);
    line-height: 1;
    display: inline-flex;
    align-items: center;
  }
  .sc-clear.unused {
    visibility: hidden;
  }
  .sc-clear:hover,
  .sc-reset:hover {
    color: var(--text-1);
  }

  .sc-warning {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 14px;
    background: var(--warn-tint);
    border-top: 1px solid var(--warn-line);
    color: #fde68a;
    font-size: var(--text-sm);
  }
  .sc-warning span {
    flex: 1;
  }

  .dlg-footer {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 10px 14px;
    background: var(--surface-2);
    border-top: 1px solid var(--line-strong);
  }

  .dlg-btns {
    display: flex;
    gap: 6px;
  }

  .btn-sm {
    background: var(--surface-2);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    padding: 5px 12px;
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--text-1);
  }
  .btn-sm:hover {
    background: var(--surface-3);
  }
  .btn-sm.primary {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--on-accent);
  }
</style>
