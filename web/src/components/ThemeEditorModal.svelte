<script>
  import { untrack } from 'svelte';
  import { api } from '../lib/api.js';
  import SlideCanvas from './SlideCanvas.svelte';
  import { tr } from '../lib/i18n.js';
  import { ask } from '../lib/ask.js';
  import { comboFromEvent } from '../lib/shortcuts.js';
  import Button from '../lib/ui/Button.svelte';
  import Dialog from '../lib/ui/Dialog.svelte';

  let {
    open = false,
    themeName = null, // null = create new theme
    /** The name of the theme that the hall sees now. */
    onScreen = null,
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

  async function requestClose() {
    if (dirty && !(await ask(t('discard_changes'), t('ask_discard'), { no: t('ask_keep_editing') }))) return;
    onClose();
  }

  function onKey(e) {
    if (!open) return;
    if (comboFromEvent(e) === 'Ctrl+S') {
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
        // Nothing to edit: back to where it was opened from.
        onClose();
        alert(`${t('edit_theme')}: ${e.message}`);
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
  <Dialog
    open flush
    class="th-window"
    title={t('theme_editor') + (dirty ? ' •' : '')}
    info={t('theme_preview_hint')}
    infoLabel={t('info')}
    width="980px" height="670px"
    closeLabel={t('close')} onClose={requestClose}
  >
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
            showProps={false}
          />
        </div>
      </div>
    </div>
    {#snippet footer()}
      <span class="th-err">{error}</span>
      <div class="th-btns">
        <Button variant="secondary" size="sm" class="btn-sm" onclick={requestClose}>{t('cancel')}</Button>
        <Button variant="primary" size="sm" class="btn-sm primary" disabled={saving} onclick={save}>
          {saving ? t('saving') : t(themeName && themeName === onScreen ? 'save_show' : 'save_theme')}
        </Button>
      </div>
    {/snippet}
  </Dialog>
{/if}

<style>
  .th-body {
    flex: 1;
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--sp-4);
    padding: var(--sp-4);
    min-height: 0;
    overflow-y: auto;
  }
  .th-controls {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    overflow-y: auto;
    padding-right: var(--sp-1);
  }
  .th-preview-col {
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: var(--sp-2);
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
    gap: var(--sp-2);
  }
  .row-3 {
    display: grid;
    grid-template-columns: 1fr 1fr 1fr;
    gap: var(--sp-2);
    align-items: end;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    font-size: var(--text-xs);
    color: var(--text-2);
  }
  .chk {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-md);
    color: var(--text-1);
    padding-bottom: var(--sp-1);
  }
  .th-input {
    background: var(--bg);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    padding: var(--sp-1) var(--sp-2);
    color: var(--text-1);
    font-size: var(--text-md);
    width: 100%;
  }
  .hint {
    font-size: var(--text-xs);
    color: var(--text-2);
    margin: 0;
    text-align: center;
  }
  .th-err {
    margin-right: auto;
    font-size: var(--text-md);
    color: var(--live-text);
  }
  .th-btns {
    display: flex;
    gap: var(--sp-2);
  }
</style>
