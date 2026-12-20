<script>
  import { api } from '../lib/api.js';
  import SlideCanvas from './SlideCanvas.svelte';

  let {
    open = false,
    themeName = null, // null = create new theme
    onClose = () => {},
    onSaved = () => {}
  } = $props();

  let draft = $state(null);
  let saving = $state(false);
  let error = $state('');

  const sampleSlide = {
    id: 'theme-preview',
    tag: 'V1',
    text: 'ИМЕТО ГОСПОДНО\nЕ ЯКА КУЛА,\n{y}ПРАВЕДНИЯТ ТИЧА ТАМ{/y}\nИ Е СПАСЕН!',
    footer: 'Притчи 18:10'
  };

  $effect(() => {
    if (open) {
      error = '';
      loadTheme();
    }
  });

  async function loadTheme() {
    if (themeName) {
      try {
        draft = await api.getTheme(themeName);
      } catch (e) {
        error = e.message;
      }
    } else {
      draft = {
        name: 'Нова тема',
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
        vertical_align: 1
      };
    }
  }

  async function save() {
    if (!draft || !draft.name.trim()) {
      error = 'Въведи име на темата.';
      return;
    }
    saving = true;
    error = '';
    try {
      await api.saveTheme(draft);
      onSaved(draft.name);
      onClose();
    } catch (e) {
      error = e.message;
    } finally {
      saving = false;
    }
  }
</script>

{#if open && draft}
  <!-- svelte-ignore a11y_click_events_have_key_events a11y_no_static_element_interactions -->
  <div class="th-backdrop" onclick={onClose}>
    <div class="th-window" onclick={(e) => e.stopPropagation()}>
      <header class="th-header">
        <strong>Редактор на тема — {draft.name}</strong>
        <button class="th-close" onclick={onClose}>×</button>
      </header>

      <div class="th-body">
        <div class="th-controls">
          <label class="field">
            <span>Име на темата</span>
            <input class="th-input" bind:value={draft.name} />
          </label>

          <div class="row-2">
            <label class="field">
              <span>Фон</span>
              <select class="th-input" bind:value={draft.background_type}>
                <option value="solid">Плътен цвят (Solid)</option>
                <option value="gradient">Градиент (Gradient)</option>
                <option value="image">Снимка (Image)</option>
                <option value="video">Видео (Video)</option>
              </select>
            </label>
            {#if draft.background_type === 'solid'}
              <label class="field">
                <span>Цвят</span>
                <input class="th-input" type="color" bind:value={draft.background_color} />
              </label>
            {:else if draft.background_type === 'gradient'}
              <label class="field">
                <span>Посока</span>
                <select class="th-input" bind:value={draft.background_direction}>
                  <option value="vertical">Вертикален</option>
                  <option value="horizontal">Хоризонтален</option>
                  <option value="circular">Радиален</option>
                  <option value="leftTop">Диагонален ↘</option>
                  <option value="leftBottom">Диагонален ↗</option>
                </select>
              </label>
            {/if}
          </div>

          {#if draft.background_type === 'gradient'}
            <div class="row-2">
              <label class="field">
                <span>Начален цвят</span>
                <input class="th-input" type="color" bind:value={draft.background_start_color} />
              </label>
              <label class="field">
                <span>Краен цвят</span>
                <input class="th-input" type="color" bind:value={draft.background_end_color} />
              </label>
            </div>
          {/if}

          <div class="row-3">
            <label class="field">
              <span>Шрифт</span>
              <input class="th-input" bind:value={draft.font_main_name} />
            </label>
            <label class="field">
              <span>Размер (pt)</span>
              <input class="th-input" type="number" min="16" max="160" bind:value={draft.font_main_size} />
            </label>
            <label class="field">
              <span>Цвят</span>
              <input class="th-input" type="color" bind:value={draft.font_main_color} />
            </label>
          </div>

          <div class="row-3">
            <label class="chk"><input type="checkbox" bind:checked={draft.font_main_bold} /> Удебелен</label>
            <label class="chk"><input type="checkbox" bind:checked={draft.font_main_italics} /> Курсив</label>
            <label class="field">
              <span>Междуредие (%)</span>
              <input class="th-input" type="number" min="-30" max="80" bind:value={draft.font_main_line_adjustment} />
            </label>
          </div>

          <div class="row-3">
            <label class="chk"><input type="checkbox" bind:checked={draft.font_main_outline} /> Контур</label>
            <label class="field">
              <span>Размер (pt)</span>
              <input class="th-input" type="number" min="0" max="8" bind:value={draft.font_main_outline_size} />
            </label>
            <label class="field">
              <span>Цвят контур</span>
              <input class="th-input" type="color" bind:value={draft.font_main_outline_color} />
            </label>
          </div>

          <div class="row-3">
            <label class="chk"><input type="checkbox" bind:checked={draft.font_main_shadow} /> Сянка</label>
            <label class="field">
              <span>Размер (pt)</span>
              <input class="th-input" type="number" min="0" max="12" bind:value={draft.font_main_shadow_size} />
            </label>
            <label class="field">
              <span>Цвят сянка</span>
              <input class="th-input" type="color" bind:value={draft.font_main_shadow_color} />
            </label>
          </div>

          <div class="row-2">
            <label class="field">
              <span>Хоризонтално</span>
              <select class="th-input" bind:value={draft.horizontal_align}>
                <option value={0}>Ляво</option>
                <option value={2}>Център</option>
                <option value={1}>Дясно</option>
                <option value={3}>Двустранно</option>
              </select>
            </label>
            <label class="field">
              <span>Вертикално</span>
              <select class="th-input" bind:value={draft.vertical_align}>
                <option value={0}>Горе</option>
                <option value={1}>Среда</option>
                <option value={2}>Долу</option>
              </select>
            </label>
          </div>

          <div class="row-2">
            <label class="field">
              <span>Размер на футър (0 = скрит)</span>
              <input class="th-input" type="number" min="0" max="48" bind:value={draft.font_footer_size} />
            </label>
            <label class="field">
              <span>Височина на футър (0 = скрит)</span>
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
          <p class="hint">1920×1080 OpenLP преглед в реално време. Записва се директно в Data/themes/.</p>
        </div>
      </div>

      <footer class="th-footer">
        <span class="th-err">{error}</span>
        <div class="th-btns">
          <button class="btn-sm" onclick={onClose}>Отказ</button>
          <button class="btn-sm primary" disabled={saving} onclick={save}>
            {saving ? 'Запазване…' : 'Запази тема'}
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
    background: #141923;
    border: 1px solid #2b364d;
    border-radius: 8px;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .th-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 10px 14px;
    background: #1b2230;
    border-bottom: 1px solid #2b364d;
  }
  .th-close {
    background: transparent;
    border: none;
    color: #94a3b8;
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
    border: 1px solid #334155;
    border-radius: 6px;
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
    font-size: 0.78rem;
    color: #94a3b8;
  }
  .chk {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 0.82rem;
    color: #e2e8f0;
    padding-bottom: 6px;
  }
  .th-input {
    background: #0b0e14;
    border: 1px solid #2b364d;
    border-radius: 5px;
    padding: 5px 7px;
    color: #fff;
    font-size: 0.83rem;
    width: 100%;
  }
  .hint {
    font-size: 0.78rem;
    color: #94a3b8;
    margin: 0;
    text-align: center;
  }
  .th-footer {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 10px 14px;
    background: #1b2230;
    border-top: 1px solid #2b364d;
  }
  .th-err {
    font-size: 0.8rem;
    color: #f87171;
  }
  .th-btns {
    display: flex;
    gap: 6px;
  }
  .btn-sm {
    background: #232c40;
    border: 1px solid #334155;
    border-radius: 5px;
    padding: 5px 12px;
    font-size: 0.82rem;
    font-weight: 600;
    color: #e2e8f0;
  }
  .btn-sm.primary {
    background: #2563eb;
    border-color: #2563eb;
    color: #fff;
  }
</style>
