<script>
  import { untrack } from 'svelte';
  import { api } from '../lib/api.js';
  import SlideCanvas from './SlideCanvas.svelte';
  import { tr } from '../lib/i18n.js';
  import { comboFromEvent } from '../lib/shortcuts.js';

  let {
    open = false,
    themeName = null, // null = create new theme
    lang = 'en',
    onClose = () => {},
    onSaved = () => {}
  } = $props();

  const t = (k) => tr(lang, k);
  let draft = $state(null);
  let original = $state('');
  let saving = $state(false);
  let error = $state('');
  let dirty = $derived(draft != null && JSON.stringify(draft) !== original);

  function requestClose() {
    if (dirty && !confirm(t('discard_changes'))) return;
    onClose();
  }

  function onKey(e) {
    if (!open) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      requestClose();
    } else if (comboFromEvent(e) === 'Ctrl+S') {
      // By the key's place too, so Ctrl+S saves with a Bulgarian layout (e.key is "я" / "с").
      e.preventDefault();
      save();
    }
  }

  const sampleSlide = {
    id: 'theme-preview',
    tag: 'V1',
    text: 'ИМЕТО ГОСПОДНО\nЕ ЯКА КУЛА,\n{y}ПРАВЕДНИЯТ ТИЧА ТАМ{/y}\nИ Е СПАСЕН!',
    footer: 'Притчи 18:10'
  };

  $effect(() => {
    if (open) {
      error = '';
      // Untracked: a new theme's draft is made and read back synchronously (see SongEditorModal).
      void themeName;
      untrack(loadTheme);
    }
  });

  async function loadTheme() {
    if (themeName) {
      // Not the theme edited last time while this one loads (edits typed into it were lost).
      draft = null;
      try {
        draft = await api.getTheme(themeName);
      } catch (e) {
        error = e.message;
        return;
      }
    } else {
      draft = {
        name: t('new_theme'),
        background_type: 'gradient',
        background_color: '#000000',
        background_start_color: '#1b2a4a',
        background_end_color: '#05070e',
        background_direction: 'vertical',
        bg_url: null,
        font_main_name: 'Arial',
        font_main_size: 72,
        font_main_color: '#FFFFFF',
        font_main_bold: true,
        font_main_italics: false,
        font_main_line_adjustment: 10,
        font_main_letter_adjustment: 0,
        font_main_override: true,
        font_main_x: 60,
        font_main_y: 60,
        font_main_width: 1800,
        font_main_height: 960,
        font_main_outline: true,
        font_main_outline_color: '#000000',
        font_main_outline_size: 1,
        font_main_shadow: true,
        font_main_shadow_color: '#000000',
        font_main_shadow_size: 2,
        font_footer_name: 'Arial',
        font_footer_size: 0,
        font_footer_color: '#FFFFFF',
        font_footer_bold: false,
        font_footer_italics: false,
        font_footer_override: true,
        font_footer_x: 10,
        font_footer_y: 972,
        font_footer_width: 0,
        font_footer_height: 0,
        font_footer_outline: false,
        font_footer_outline_color: '#000000',
        font_footer_outline_size: 2,
        font_footer_shadow: true,
        font_footer_shadow_color: '#000000',
        font_footer_shadow_size: 5,
        horizontal_align: 2,
        vertical_align: 1,
        horizontal_align_footer: 0,
        vertical_align_footer: 0
      };
    }
    original = JSON.stringify(draft);
  }

  async function save() {
    if (!draft || saving) return;
    if (!draft.name.trim()) {
      error = t('theme_name_required');
      return;
    }
    saving = true;
    error = '';
    try {
      if (themeName) await api.updateTheme(themeName, draft);
      else await api.createTheme(draft);
      original = JSON.stringify(draft);
      onSaved(draft.name);
      onClose();
    } catch (e) {
      error = e.message;
    } finally {
      saving = false;
    }
  }
</script>

<svelte:window onkeydown={onKey} />

{#if open && draft}
  <div class="th-backdrop">
    <div class="th-window" role="dialog" aria-modal="true">
      <header class="th-header">
        <strong>{t('theme_editor')} — {draft.name}{dirty ? ' •' : ''}</strong>
        <button class="th-close" title={t('close')} onclick={requestClose}>×</button>
      </header>

      <div class="th-body">
        <div class="th-controls">
          <label class="field">
            <span>{t('theme_name')}</span>
            <input class="th-input" bind:value={draft.name} />
          </label>

          <div class="row-2">
            <label class="field">
              <span>{t('background')}</span>
              <select class="th-input" bind:value={draft.background_type}>
                <option value="solid">{t('bg_solid')}</option>
                <option value="gradient">{t('bg_gradient')}</option>
                <option value="image">{t('bg_image')}</option>
                <option value="video">{t('bg_video')}</option>
              </select>
            </label>
            {#if draft.background_type === 'solid'}
              <label class="field">
                <span>{t('color')}</span>
                <input class="th-input" type="color" bind:value={draft.background_color} />
              </label>
            {:else if draft.background_type === 'gradient'}
              <label class="field">
                <span>{t('direction')}</span>
                <select class="th-input" bind:value={draft.background_direction}>
                  <option value="vertical">{t('dir_vertical')}</option>
                  <option value="horizontal">{t('dir_horizontal')}</option>
                  <option value="circular">{t('dir_circular')}</option>
                  <option value="leftTop">{t('dir_diagonal')} ↘</option>
                  <option value="leftBottom">{t('dir_diagonal')} ↗</option>
                </select>
              </label>
            {/if}
          </div>

          {#if draft.background_type === 'gradient'}
            <div class="row-2">
              <label class="field">
                <span>{t('start_color')}</span>
                <input class="th-input" type="color" bind:value={draft.background_start_color} />
              </label>
              <label class="field">
                <span>{t('end_color')}</span>
                <input class="th-input" type="color" bind:value={draft.background_end_color} />
              </label>
            </div>
          {/if}

          <div class="row-3">
            <label class="field">
              <span>{t('font')}</span>
              <input class="th-input" bind:value={draft.font_main_name} />
            </label>
            <label class="field">
              <span>{t('size_pt')}</span>
              <input class="th-input" type="number" min="16" max="160" bind:value={draft.font_main_size} />
            </label>
            <label class="field">
              <span>{t('color')}</span>
              <input class="th-input" type="color" bind:value={draft.font_main_color} />
            </label>
          </div>

          <div class="row-3">
            <label class="chk"><input type="checkbox" bind:checked={draft.font_main_bold} /> {t('bold')}</label>
            <label class="chk"><input type="checkbox" bind:checked={draft.font_main_italics} /> {t('italic')}</label>
            <label class="field">
              <span>{t('line_spacing')}</span>
              <input class="th-input" type="number" min="-30" max="80" bind:value={draft.font_main_line_adjustment} />
            </label>
          </div>

          <div class="row-3">
            <label class="chk"><input type="checkbox" bind:checked={draft.font_main_outline} /> {t('outline')}</label>
            <label class="field">
              <span>{t('size_pt')}</span>
              <input class="th-input" type="number" min="0" max="8" bind:value={draft.font_main_outline_size} />
            </label>
            <label class="field">
              <span>{t('outline_color')}</span>
              <input class="th-input" type="color" bind:value={draft.font_main_outline_color} />
            </label>
          </div>

          <div class="row-3">
            <label class="chk"><input type="checkbox" bind:checked={draft.font_main_shadow} /> {t('shadow')}</label>
            <label class="field">
              <span>{t('size_pt')}</span>
              <input class="th-input" type="number" min="0" max="12" bind:value={draft.font_main_shadow_size} />
            </label>
            <label class="field">
              <span>{t('shadow_color')}</span>
              <input class="th-input" type="color" bind:value={draft.font_main_shadow_color} />
            </label>
          </div>

          <div class="row-2">
            <label class="field">
              <span>{t('horizontal_align')}</span>
              <select class="th-input" bind:value={draft.horizontal_align}>
                <option value={0}>{t('align_left')}</option>
                <option value={2}>{t('align_center')}</option>
                <option value={1}>{t('align_right')}</option>
                <option value={3}>{t('align_justify')}</option>
              </select>
            </label>
            <label class="field">
              <span>{t('vertical_align')}</span>
              <select class="th-input" bind:value={draft.vertical_align}>
                <option value={0}>{t('loc_top')}</option>
                <option value={1}>{t('loc_middle')}</option>
                <option value={2}>{t('loc_bottom')}</option>
              </select>
            </label>
          </div>

          <div class="row-2">
            <label class="field">
              <span>{t('footer_horizontal_align')}</span>
              <select class="th-input" bind:value={draft.horizontal_align_footer}>
                <option value={0}>{t('align_left')}</option>
                <option value={2}>{t('align_center')}</option>
                <option value={1}>{t('align_right')}</option>
                <option value={3}>{t('align_justify')}</option>
              </select>
            </label>
            <label class="field">
              <span>{t('footer_vertical_align')}</span>
              <select class="th-input" bind:value={draft.vertical_align_footer}>
                <option value={0}>{t('loc_top')}</option>
                <option value={1}>{t('loc_middle')}</option>
                <option value={2}>{t('loc_bottom')}</option>
              </select>
            </label>
          </div>

          <div class="row-2">
            <label class="field">
              <span>{t('footer_size')}</span>
              <input class="th-input" type="number" min="0" max="48" bind:value={draft.font_footer_size} />
            </label>
            <label class="field">
              <span>{t('footer_height')}</span>
              <input class="th-input" type="number" min="0" max="200" bind:value={draft.font_footer_height} />
            </label>
          </div>
        </div>

        <div class="th-preview-col">
          <div class="th-preview-box">
            <SlideCanvas
              slide={sampleSlide}
              theme={draft}
              media={null}
              propsLayer={null}
              mask="normal"
              animate={false}
              showProps={false}
            />
          </div>
          <p class="hint">{t('theme_preview_hint')}</p>
        </div>
      </div>

      <footer class="th-footer">
        <span class="th-err">{error}</span>
        <div class="th-btns">
          <button class="btn-sm" onclick={requestClose}>{t('cancel')}</button>
          <button class="btn-sm primary" disabled={saving} onclick={save}>
            {saving ? t('saving') : t('save_theme')}
          </button>
        </div>
      </footer>
    </div>
  </div>
{/if}

<style>
  .th-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.72);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 85;
    padding: 16px;
  }
  .th-window {
    width: min(980px, 100%);
    height: min(650px, 92vh);
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-md);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .th-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 10px 14px;
    background: var(--surface-2);
    border-bottom: 1px solid var(--line-strong);
  }
  .th-close {
    background: transparent;
    border: none;
    color: var(--text-2);
    font-size: 1.2rem;
  }
  .th-body {
    flex: 1;
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 16px;
    padding: 14px;
    min-height: 0;
    overflow-y: auto;
  }
  .th-controls {
    display: flex;
    flex-direction: column;
    gap: 9px;
    overflow-y: auto;
    padding-right: 4px;
  }
  .th-preview-col {
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 8px;
  }
  .th-preview-box {
    width: 100%;
    aspect-ratio: 16 / 9;
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    overflow: hidden;
  }
  .row-2 {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }
  .row-3 {
    display: grid;
    grid-template-columns: 1fr 1fr 1fr;
    gap: 8px;
    align-items: end;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: var(--text-xs);
    color: var(--text-2);
  }
  .chk {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: var(--text-sm);
    color: var(--text-1);
    padding-bottom: 6px;
  }
  .th-input {
    background: var(--bg);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    padding: 5px 7px;
    color: var(--text-1);
    font-size: var(--text-sm);
    width: 100%;
  }
  .hint {
    font-size: var(--text-xs);
    color: var(--text-2);
    margin: 0;
    text-align: center;
  }
  .th-footer {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 10px 14px;
    background: var(--surface-2);
    border-top: 1px solid var(--line-strong);
  }
  .th-err {
    font-size: var(--text-sm);
    color: #f87171;
  }
  .th-btns {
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
  .btn-sm.primary {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--on-accent);
  }
</style>
