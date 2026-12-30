<script>
  // Tools > Manage Macros…: view, test-run, create, edit, reorder steps, delete and reset macros.
  import { mdiArrowDown, mdiArrowUp, mdiDeleteOutline, mdiPlay, mdiPlus, mdiRestore } from '@mdi/js';
  import { api } from '../lib/api.js';
  import { tr, trCount } from '../lib/i18n.js';
  import { ask } from '../lib/ask.js';
  import {
    MACRO_ACTION_TYPES,
    MACRO_COLORS,
    MASK_MODES,
    defaultAction,
    macroName,
    moveStep,
    normalizeMacroDraft
  } from '../lib/macros.js';
  import Icon from './Icon.svelte';
  import Button from '../lib/ui/Button.svelte';
  import Dialog from '../lib/ui/Dialog.svelte';
  import Field from '../lib/ui/Field.svelte';

  let { open = false, macros = [], lang = 'en', onClose = () => {} } = $props();
  const t = (k) => tr(lang, k);

  let selectedId = $state(null);
  let creating = $state(false);
  let draftName = $state('');
  let draftColor = $state(MACRO_COLORS[0]);
  let draftActions = $state([]);
  let newStepType = $state('set_mask');
  let busy = $state(false);
  let err = $state('');

  let selected = $derived(creating ? null : macros.find((m) => m.id === selectedId));

  function macroLabel(m) {
    return macroName(m, lang);
  }

  function stepCountLabel(n) {
    return trCount(lang, n, 'macro_step_count_1', 'macro_step_count');
  }

  function selectMacro(m) {
    creating = false;
    selectedId = m.id;
    draftName = macroLabel(m);
    draftColor = m.color || MACRO_COLORS[0];
    draftActions = (m.actions || []).map((a) => ({ ...a }));
    err = '';
  }

  function startNew() {
    creating = true;
    selectedId = null;
    draftName = '';
    draftColor = MACRO_COLORS[0];
    draftActions = [defaultAction('set_mask')];
    err = '';
  }

  $effect(() => {
    if (open) {
      if (!creating) {
        const current = macros.find((m) => m.id === selectedId);
        if (!current && macros.length > 0) {
          selectMacro(macros[0]);
        } else if (!current && macros.length === 0) {
          selectedId = null;
        }
      }
    }
  });

  function addStep() {
    draftActions = [...draftActions, defaultAction(newStepType)];
  }

  function removeStep(idx) {
    draftActions = draftActions.filter((_, i) => i !== idx);
  }

  function reorderStep(idx, delta) {
    draftActions = moveStep(draftActions, idx, delta);
  }

  function updateStep(idx, patch) {
    draftActions = draftActions.map((a, i) => (i === idx ? { ...a, ...patch } : a));
  }

  async function save() {
    const payload = normalizeMacroDraft({
      // A built-in's own name, left as it was, stays translatable.
      name: selected && draftName === macroLabel(selected) ? selected.name : draftName,
      color: draftColor,
      actions: draftActions
    });
    if (!payload.name) {
      err = t('macro_name_required');
      return;
    }
    busy = true;
    err = '';
    try {
      if (creating) {
        const snap = await api.createMacro(payload);
        const added = snap?.macros?.[snap.macros.length - 1];
        if (added) selectMacro(added);
        else creating = false;
      } else if (selectedId) {
        await api.updateMacro(selectedId, payload);
      }
    } catch (e) {
      err = e.message;
    } finally {
      busy = false;
    }
  }

  async function removeSelected() {
    if (!selectedId || creating) return;
    const m = macros.find((x) => x.id === selectedId);
    if (!m) return;
    if (!(await ask(t('macro_delete_confirm').replace('{name}', macroLabel(m)), t('ask_delete_macro')))) return;
    busy = true;
    err = '';
    try {
      const snap = await api.deleteMacro(selectedId);
      const next = snap?.macros?.[0];
      if (next) selectMacro(next);
      else {
        selectedId = null;
        draftName = '';
        draftActions = [];
      }
    } catch (e) {
      err = e.message;
    } finally {
      busy = false;
    }
  }

  async function resetDefaults() {
    if (!(await ask(t('macro_reset_confirm'), t('macro_reset_defaults')))) return;
    busy = true;
    err = '';
    try {
      const snap = await api.resetMacros();
      const first = snap?.macros?.[0];
      if (first) selectMacro(first);
    } catch (e) {
      err = e.message;
    } finally {
      busy = false;
    }
  }

  async function runMacro(id, e) {
    e?.stopPropagation();
    try {
      await api.runMacro(id);
    } catch (ex) {
      err = ex.message;
    }
  }
</script>

{#if open}
  <Dialog
    open
    flush
    class="macros-dialog"
    title={t('macros_dialog_title')}
    width="820px"
    closeLabel={t('close')}
    closeDisabled={busy}
    onClose={() => !busy && onClose()}
  >
    <div class="mc-layout">
      <aside class="mc-list-pane">
        <div class="mc-list-head">
          <Button variant="primary" size="sm" onclick={startNew} disabled={busy}>
            <Icon path={mdiPlus} size={16} />
            {t('macro_new')}
          </Button>
          <Button variant="ghost" size="sm" onclick={resetDefaults} disabled={busy} title={t('macro_reset_defaults')}>
            <Icon path={mdiRestore} size={16} />
          </Button>
        </div>

        <div class="mc-list" role="listbox" aria-label={t('macros_label')}>
          {#each macros as m (m.id)}
            <div
              class="mc-item"
              class:active={!creating && selectedId === m.id}
              role="option"
              aria-selected={!creating && selectedId === m.id}
              tabindex="0"
              onclick={() => selectMacro(m)}
              onkeydown={(e) => (e.key === 'Enter' || e.key === ' ') && selectMacro(m)}
            >
              <span class="mc-dot" style="background: {m.color};"></span>
              <div class="mc-item-meta">
                <div class="mc-item-name">{macroLabel(m)}</div>
                <div class="mc-item-sub">{stepCountLabel((m.actions || []).length)}</div>
              </div>
              <button
                type="button"
                class="mc-run-btn"
                title={t('macro_test_run')}
                onclick={(e) => runMacro(m.id, e)}
              >
                <Icon path={mdiPlay} size={16} />
              </button>
            </div>
          {/each}
        </div>
      </aside>

      <section class="mc-editor-pane">
        {#if creating || selectedId}
          <div class="mc-form-row">
            <div class="mc-name-col">
              <Field
                label={t('macro_name_label')}
                placeholder={t('macro_name_placeholder')}
                bind:value={draftName}
                size="sm"
                error={err && !draftName.trim() ? err : ''}
              />
            </div>
            <div class="mc-color-col">
              <span class="mc-label">{t('macro_color_label')}</span>
              <div class="mc-swatches">
                {#each MACRO_COLORS as c}
                  <button
                    type="button"
                    class="mc-swatch"
                    class:picked={draftColor.toLowerCase() === c}
                    style="background: {c};"
                    aria-label={c}
                    onclick={() => (draftColor = c)}
                  ></button>
                {/each}
                <input type="color" class="mc-color-input" bind:value={draftColor} aria-label={t('macro_color_label')} />
              </div>
            </div>
          </div>

          <div class="mc-steps-head">
            <span class="mc-label">{t('macro_steps_label')}</span>
          </div>

          <div class="mc-steps">
            {#if draftActions.length === 0}
              <div class="mc-empty">{t('macro_steps_empty')}</div>
            {:else}
              {#each draftActions as step, idx}
                <div class="mc-step">
                  <span class="mc-step-num">{idx + 1}</span>
                  <div class="mc-step-body">
                    <span class="mc-step-type">{t(`macro_act_${step.type}`)}</span>

                    {#if step.type === 'set_mask'}
                      <select
                        class="mc-select"
                        value={step.mode}
                        onchange={(e) => updateStep(idx, { mode: e.currentTarget.value })}
                      >
                        {#each MASK_MODES as mode}
                          <option value={mode}>{t(`macro_mask_${mode}`)}</option>
                        {/each}
                      </select>
                    {:else if step.type === 'set_logo'}
                      <select
                        class="mc-select"
                        value={step.visible ? 'show' : 'hide'}
                        onchange={(e) => updateStep(idx, { visible: e.currentTarget.value === 'show' })}
                      >
                        <option value="show">{t('macro_logo_show')}</option>
                        <option value="hide">{t('macro_logo_hide')}</option>
                      </select>
                    {:else if step.type === 'mpv_fade_out'}
                      <label class="mc-inline-param">
                        <span>{t('macro_duration_ms')}</span>
                        <input
                          type="number"
                          class="mc-num"
                          min="0"
                          max="60000"
                          step="100"
                          value={step.duration_ms}
                          oninput={(e) => updateStep(idx, { duration_ms: Number(e.currentTarget.value) })}
                        />
                      </label>
                    {:else if step.type === 'mpv_fade_in'}
                      <label class="mc-inline-param">
                        <span>{t('macro_duration_ms')}</span>
                        <input
                          type="number"
                          class="mc-num"
                          min="0"
                          max="60000"
                          step="100"
                          value={step.duration_ms}
                          oninput={(e) => updateStep(idx, { duration_ms: Number(e.currentTarget.value) })}
                        />
                      </label>
                      <label class="mc-inline-param">
                        <span>{t('macro_target_volume')}</span>
                        <input
                          type="number"
                          class="mc-num sm"
                          min="0"
                          max="100"
                          step="5"
                          value={step.target_volume}
                          oninput={(e) => updateStep(idx, { target_volume: Number(e.currentTarget.value) })}
                        />
                      </label>
                    {:else if step.type === 'set_background'}
                      <span class="mc-step-chip">{step.kind}</span>
                    {/if}
                  </div>

                  <div class="mc-step-actions">
                    <button
                      type="button"
                      class="mc-icon-btn"
                      disabled={idx === 0}
                      onclick={() => reorderStep(idx, -1)}
                      aria-label="Move up"
                    >
                      <Icon path={mdiArrowUp} size={16} />
                    </button>
                    <button
                      type="button"
                      class="mc-icon-btn"
                      disabled={idx === draftActions.length - 1}
                      onclick={() => reorderStep(idx, 1)}
                      aria-label="Move down"
                    >
                      <Icon path={mdiArrowDown} size={16} />
                    </button>
                    <button
                      type="button"
                      class="mc-icon-btn danger"
                      onclick={() => removeStep(idx)}
                      aria-label={t('delete')}
                    >
                      <Icon path={mdiDeleteOutline} size={16} />
                    </button>
                  </div>
                </div>
              {/each}
            {/if}
          </div>

          <div class="mc-add-bar">
            <select class="mc-select grow" bind:value={newStepType}>
              {#each MACRO_ACTION_TYPES as atype}
                <option value={atype}>{t(`macro_act_${atype}`)}</option>
              {/each}
            </select>
            <Button variant="secondary" size="sm" onclick={addStep}>
              <Icon path={mdiPlus} size={16} />
              {t('macro_add_step')}
            </Button>
          </div>

          {#if err && draftName.trim()}
            <p class="mc-err" role="alert">{err}</p>
          {/if}
        {:else}
          <div class="mc-empty-center">{t('macro_select_hint')}</div>
        {/if}
      </section>
    </div>

    {#snippet footer()}
      <div class="mc-footer">
        <div class="mc-footer-left">
          {#if !creating && selectedId}
            <Button variant="danger" size="sm" onclick={removeSelected} disabled={busy}>
              {t('delete')}
            </Button>
            <Button variant="secondary" size="sm" onclick={(e) => runMacro(selectedId, e)} disabled={busy}>
              <Icon path={mdiPlay} size={16} />
              {t('macro_test_run')}
            </Button>
          {/if}
        </div>
        <div class="mc-footer-right">
          <Button variant="ghost" size="sm" onclick={onClose} disabled={busy}>{t('close')}</Button>
          {#if creating || selectedId}
            <Button variant="primary" size="sm" onclick={save} disabled={busy}>{t('save')}</Button>
          {/if}
        </div>
      </div>
    {/snippet}
  </Dialog>
{/if}

<style>
  .mc-layout {
    display: grid;
    grid-template-columns: 240px 1fr;
    min-height: 420px;
    max-height: 68vh;
  }

  .mc-list-pane {
    display: flex;
    flex-direction: column;
    border-right: 1px solid var(--line);
    background: var(--surface-1);
    min-height: 0;
  }

  .mc-list-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
    padding: var(--sp-3);
    border-bottom: 1px solid var(--line);
  }

  .mc-list {
    flex: 1;
    overflow-y: auto;
    padding: var(--sp-2);
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
  }

  .mc-item {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--r-sm);
    cursor: pointer;
    color: var(--text-1);
    transition: background var(--t-fast);
  }

  .mc-item:hover {
    background: var(--surface-2);
  }

  .mc-item.active {
    background: var(--surface-3);
    outline: 1px solid var(--line-strong);
  }

  .mc-dot {
    width: 8px;
    height: 8px;
    border-radius: var(--r-full);
    flex-shrink: 0;
  }

  .mc-item-meta {
    flex: 1;
    min-width: 0;
  }

  .mc-item-name {
    font-size: var(--text-md);
    font-weight: 400;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .mc-item-sub {
    font-size: var(--text-xs);
    color: var(--text-3);
  }

  .mc-run-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 24px;
    height: 24px;
    border: 0;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--text-2);
    cursor: pointer;
    flex-shrink: 0;
  }

  .mc-run-btn:hover {
    background: var(--surface-1);
    color: var(--text-1);
  }

  .mc-editor-pane {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding: var(--sp-4);
    overflow-y: auto;
    min-height: 0;
  }

  .mc-form-row {
    display: flex;
    gap: var(--sp-4);
    flex-wrap: wrap;
    align-items: flex-start;
  }

  .mc-name-col {
    flex: 1 1 220px;
  }

  .mc-color-col {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
  }

  .mc-label {
    font-size: var(--text-md);
    font-weight: 400;
    color: var(--text-2);
  }

  .mc-swatches {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    height: var(--h-sm);
  }

  .mc-swatch {
    width: 20px;
    height: 20px;
    border-radius: var(--r-full);
    border: 2px solid transparent;
    cursor: pointer;
    padding: 0;
  }

  .mc-swatch.picked {
    border-color: var(--text-1);
    box-shadow: 0 0 0 2px var(--surface-1);
  }

  .mc-color-input {
    width: 26px;
    height: 24px;
    padding: 0;
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    background: transparent;
    cursor: pointer;
  }

  .mc-steps-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .mc-steps {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    flex: 1;
    min-height: 140px;
  }

  .mc-step {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-2) var(--sp-3);
    background: var(--surface-2);
    border: 1px solid var(--line);
    border-radius: var(--r-sm);
  }

  .mc-step-num {
    width: 20px;
    font-size: var(--text-xs);
    color: var(--text-3);
    text-align: center;
    flex-shrink: 0;
  }

  .mc-step-body {
    flex: 1;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--sp-2);
    min-width: 0;
  }

  .mc-step-type {
    font-size: var(--text-md);
    font-weight: 400;
    color: var(--text-1);
  }

  .mc-step-chip {
    font-size: var(--text-xs);
    padding: var(--sp-1) var(--sp-2);
    border-radius: var(--r-sm);
    background: var(--surface-3);
    color: var(--text-2);
  }

  .mc-select {
    height: 32px;
    padding: 0 var(--sp-2);
    border-radius: var(--r-sm);
    border: 1px solid var(--line-strong);
    background: var(--surface-1);
    color: var(--text-1);
    font-size: var(--text-md);
  }

  .mc-select.grow {
    flex: 1;
  }

  .mc-inline-param {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-xs);
    color: var(--text-2);
  }

  .mc-num {
    width: 78px;
    height: 32px;
    padding: 0 var(--sp-2);
    border-radius: var(--r-sm);
    border: 1px solid var(--line-strong);
    background: var(--surface-1);
    color: var(--text-1);
    font-size: var(--text-md);
  }

  .mc-num.sm {
    width: 58px;
  }

  .mc-step-actions {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
    flex-shrink: 0;
  }

  .mc-icon-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 24px;
    height: 24px;
    border: 0;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--text-2);
    cursor: pointer;
  }

  .mc-icon-btn:hover:not(:disabled) {
    background: var(--surface-3);
    color: var(--text-1);
  }

  .mc-icon-btn.danger:hover:not(:disabled) {
    color: var(--live);
  }

  .mc-icon-btn:disabled {
    opacity: 0.35;
    cursor: default;
  }

  .mc-add-bar {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding-top: var(--sp-2);
    border-top: 1px solid var(--line);
  }

  .mc-empty,
  .mc-empty-center {
    color: var(--text-3);
    font-size: var(--text-md);
    padding: var(--sp-4);
    text-align: center;
  }

  .mc-empty-center {
    margin: auto;
  }

  .mc-err {
    color: var(--live);
    font-size: var(--text-md);
    margin: 0;
  }

  .mc-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    width: 100%;
    gap: var(--sp-2);
  }

  .mc-footer-left,
  .mc-footer-right {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }

  @media (max-width: 640px) {
    .mc-layout {
      grid-template-columns: 1fr;
    }
    .mc-list-pane {
      border-right: 0;
      border-bottom: 1px solid var(--line);
      max-height: 180px;
    }
  }
</style>
