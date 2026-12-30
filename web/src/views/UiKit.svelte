<script>
  import {
    mdiChevronLeft,
    mdiChevronRight,
    mdiDotsHorizontal,
    mdiMagnify,
    mdiMusicNote,
    mdiBookOpenVariant,
    mdiPalette,
    mdiPencil,
    mdiPlus,
    mdiDeleteOutline,
    mdiExportVariant,
    mdiPrinter,
  } from '@mdi/js';
  import {
    Button,
    Chip,
    Dialog,
    EmptyState,
    Field,
    Keycap,
    Menu,
    MenuItem,
    Popover,
    Segmented,
    Switch,
    Toast,
  } from '../lib/ui/index.js';
  import Icon from '../components/Icon.svelte';

  let scope = $state('songs');
  let gridSize = $state('md');
  let query = $state('');
  let outputMode = $state('show');
  let unblankOnLive = $state(true);
  let thumbBg = $state(false);
  let dialogOpen = $state(false);
  let menuOpen = $state(false);
  let popOpen = $state(false);

  const scopeItems = [
    { value: 'songs', label: 'Песни' },
    { value: 'bibles', label: 'Библия' },
    { value: 'slides', label: 'Слайдове' },
    { value: 'media', label: 'Медия' },
  ];

  const sizeItems = [
    { value: 'sm', label: 'Малки' },
    { value: 'md', label: 'Средни' },
    { value: 'lg', label: 'Големи' },
  ];

  const menuItems = [
    { label: 'Редактирай песента', icon: mdiPencil, keycap: 'E' },
    { label: 'Печат на службата', icon: mdiPrinter, keycap: 'Ctrl+P' },
    { label: 'Запази като .osz', icon: mdiExportVariant, keycap: 'Ctrl+S' },
    { separator: true },
    { label: 'Премахни от службата', icon: mdiDeleteOutline, keycap: 'Del', danger: true },
  ];
</script>

<main class="kit-page" lang="bg">
  <header class="kit-header">
    <div>
      <h1>OpenWorship UI Kit</h1>
      <p>Svelte 5 · Dim-room broadcast tokens · 1280×800 X200s floor</p>
    </div>
    <div class="kit-status">
      <Chip tone="ok" dot label="Проектор" />
      <Chip tone="ok" dot label="2 телефона" />
      <Chip tone="live" dot uppercase label="НА ЕКРАНА" />
    </div>
  </header>

  <div class="kit-grid">
    <!-- Column 1: Buttons, Output Controls & Chips -->
    <section class="kit-region">
      <div class="kit-region-head">
        <h2>Бутони и изход</h2>
        <span class="kit-meta">4 варианта · 3 височини</span>
      </div>

      <div class="kit-block">
        <div class="kit-row">
          <Button variant="primary" icon={mdiChevronRight} keycap="→">Напред</Button>
          <Button variant="secondary" icon={mdiPencil}>Редактирай</Button>
          <Button variant="ghost" icon={mdiPlus}>Добави</Button>
          <Button variant="danger" icon={mdiDeleteOutline}>Изтрий</Button>
        </div>
        <div class="kit-row">
          <Button variant="secondary" size="sm" icon={mdiChevronLeft}>Назад</Button>
          <Button variant="secondary" size="sm" disabled>Неактивен</Button>
          <Button variant="secondary" size="sm" loading>Зареждане</Button>
          <Button variant="ghost" size="sm" icon={mdiDotsHorizontal} iconOnly ariaLabel="Още действия" title="Още действия" />
        </div>
      </div>

      <div class="kit-divider"></div>

      <div class="kit-block">
        <div class="kit-subhead">Управление на проектора (2×2)</div>
        <div class="output-grid">
          <Button
            variant="secondary"
            size="lg"
            fullWidth
            keycap="↵"
            active={outputMode === 'show'}
            activeTone="live"
            onclick={() => (outputMode = 'show')}
          >
            Покажи
          </Button>
          <Button
            variant="secondary"
            size="lg"
            fullWidth
            keycap="."
            active={outputMode === 'black'}
            activeTone="warn"
            onclick={() => (outputMode = 'black')}
          >
            Черно
          </Button>
          <Button
            variant="secondary"
            size="lg"
            fullWidth
            keycap="L"
            active={outputMode === 'theme'}
            activeTone="warn"
            onclick={() => (outputMode = 'theme')}
          >
            Само фон
          </Button>
          <Button
            variant="secondary"
            size="lg"
            fullWidth
            keycap="D"
            active={outputMode === 'desktop'}
            activeTone="warn"
            onclick={() => (outputMode = 'desktop')}
          >
            Плот
          </Button>
        </div>
      </div>

      <div class="kit-divider"></div>

      <div class="kit-block">
        <div class="kit-subhead">Секции и състояния</div>
        <div class="kit-row">
          <Chip tone="verse" label="V1" />
          <Chip tone="chorus" label="C1" />
          <Chip tone="bridge" label="B1" />
          <Chip tone="pre" label="P1" />
          <Chip tone="other" label="Край" />
          <Chip tone="live" dot uppercase label="НА ЕКРАНА" />
          <Chip tone="next" uppercase label="СЛЕДВА" />
          <Chip tone="warn" uppercase label="ЧЕРНО" />
        </div>
        <div class="kit-row">
          <Keycap key="1" />
          <Keycap key="C" />
          <Keycap key="↵" />
          <Keycap key="." />
          <Keycap key="Ctrl+K" />
        </div>
      </div>
    </section>

    <!-- Column 2: State Language (Service Rows + Slide Cards) -->
    <section class="kit-region">
      <div class="kit-region-head">
        <h2>Език на състоянията</h2>
        <span class="kit-meta">Без удебеляване при „На екрана“</span>
      </div>

      <div class="kit-list">
        <div class="demo-row">
          <Icon path={mdiMusicNote} size={16} />
          <span class="demo-title ow-ellipsis">Колко чудна благодат</span>
          <span class="demo-count ow-tabular">4</span>
        </div>
        <div class="demo-row is-selected">
          <Icon path={mdiBookOpenVariant} size={16} />
          <span class="demo-title ow-ellipsis">Псалми 23:1-6 (РИ ББД)</span>
          <Chip tone="neutral" label="Преглед" />
        </div>
        <div class="demo-row is-live">
          <span class="live-dot" aria-hidden="true"></span>
          <span class="demo-title ow-ellipsis">Светлина в нощта</span>
          <Chip tone="live" uppercase label="НА ЕКРАНА" />
        </div>
        <div class="demo-row is-next">
          <Icon path={mdiMusicNote} size={16} />
          <span class="demo-title ow-ellipsis">Утринна песен</span>
          <Chip tone="next" uppercase label="СЛЕДВА" />
        </div>
      </div>

      <div class="kit-divider"></div>

      <div class="slide-cards">
        <div class="slide-card">
          <div class="slide-card-top">
            <Chip tone="verse" label="V1" />
            <span class="slide-num ow-tabular">1</span>
          </div>
          <p class="slide-lyric">Когато нощта е най-дълга<br />и пътят не се вижда</p>
        </div>

        <div class="slide-card is-live">
          <div class="slide-card-top">
            <Chip tone="chorus" label="C1" />
            <Chip tone="live" dot uppercase label="НА ЕКРАНА" />
          </div>
          <p class="slide-lyric">Ти си моята надежда,<br />в Тебе е силата ми</p>
        </div>

        <div class="slide-card is-next">
          <div class="slide-card-top">
            <Chip tone="verse" label="V2" />
            <Chip tone="next" uppercase label="СЛЕДВА" />
          </div>
          <p class="slide-lyric">Когато думите свършат<br />и сърцето е празно</p>
        </div>
      </div>

      <div class="kit-divider"></div>

      <Toast
        tone="neutral"
        message="Премахнато от службата: „Утринна песен“"
        actionLabel="Отмени"
        onAction={() => {}}
      />
    </section>

    <!-- Column 3: Inputs, Switches, Segmented, Overlays & Empty State -->
    <section class="kit-region">
      <div class="kit-region-head">
        <h2>Форми и наслагвания</h2>
        <span class="kit-meta">без външни библиотеки</span>
      </div>

      <Field
        icon={mdiMagnify}
        placeholder="Търси песен, стих (Йоан 3:16)…"
        bind:value={query}
      >
        {#snippet trailing()}
          <Keycap key="Ctrl+K" />
        {/snippet}
      </Field>

      <Field
        label="CCLI номер на църквата"
        placeholder="напр. 1234567"
        error="Въведете само цифри."
      />

      <Segmented bind:value={scope} items={scopeItems} fullWidth />
      <Segmented bind:value={gridSize} items={sizeItems} />

      <div class="kit-divider"></div>

      <Switch
        bind:checked={unblankOnLive}
        label="Махни черния екран при нов слайд"
        description="Автоматично показва слайда при изпращане на живо."
      />
      <Switch
        bind:checked={thumbBg}
        label="Миниатюри с фоново изображение"
        description="Изключено по подразбиране за по-бърза работа на стар лаптоп."
      />

      <div class="kit-divider"></div>

      <div class="kit-row">
        <Button variant="secondary" size="sm" onclick={() => (dialogOpen = true)}>
          Отвори диалог
        </Button>

        <Menu bind:open={menuOpen} align="end">
          {#snippet trigger(props)}
            <Button {...props} variant="secondary" size="sm" icon={mdiDotsHorizontal}>
              Меню
            </Button>
          {/snippet}
          {#each menuItems as item}
            {#if item.separator}
              <div class="ow-menu-sep"></div>
            {:else}
              <MenuItem icon={item.icon} keycap={item.keycap} danger={item.danger} disabled={item.disabled} onclick={() => { menuOpen = false; item.onSelect?.(); }}>{item.label}</MenuItem>
            {/if}
          {/each}
        </Menu>

        <Popover bind:open={popOpen} width="240px">
          {#snippet trigger(props)}
            <Button {...props} variant="secondary" size="sm" icon={mdiPalette}>
              Тема ▾
            </Button>
          {/snippet}
          <div class="pop-demo">
            <strong>Тема за тази песен</strong>
            <p>Изборът важи само за текущия елемент в службата.</p>
            <Button variant="primary" size="sm" fullWidth onclick={() => (popOpen = false)}>
              По подразбиране
            </Button>
          </div>
        </Popover>
      </div>

      <div class="kit-divider"></div>

      <EmptyState
        icon={mdiPalette}
        title="Няма теми"
        message="Създайте нова тема или внесете готов файл от OpenLP."
      >
        {#snippet actions()}
          <Button variant="primary" size="sm" icon={mdiPlus}>Нова тема</Button>
          <Button variant="secondary" size="sm">Импортирай .otz</Button>
        {/snippet}
      </EmptyState>
    </section>
  </div>

  <Dialog
    bind:open={dialogOpen}
    title="Премахване на песента?"
    description="Песента ще остане в библиотеката, но ще бъде премахната от текущата служба."
  >
    <p class="dlg-copy">Можете да я добавите отново по всяко време от полето за търсене.</p>
    {#snippet footer()}
      <Button variant="ghost" onclick={() => (dialogOpen = false)}>Отказ</Button>
      <Button variant="danger" onclick={() => (dialogOpen = false)}>Премахни</Button>
    {/snippet}
  </Dialog>
</main>

<style>
  .kit-page {
    min-height: 100%;
    background: var(--bg);
    padding: var(--sp-3);
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }

  .kit-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-4);
    padding: var(--sp-2) var(--sp-3);
    background: var(--surface-1);
    border-radius: var(--r-md);
  }

  .kit-header h1 {
    margin: 0;
    font-size: var(--text-lg);
    line-height: var(--lh-lg);
    font-weight: 600;
  }

  .kit-header p {
    margin: 0;
    font-size: var(--text-xs);
    color: var(--text-2);
  }

  .kit-status {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }

  .kit-grid {
    flex: 1;
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: var(--sp-2);
    align-items: start;
  }

  .kit-region {
    background: var(--surface-1);
    border-radius: var(--r-md);
    padding: var(--sp-4);
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }

  .kit-region-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--sp-2);
  }

  .kit-region-head h2 {
    margin: 0;
    font-size: var(--text-lg);
    line-height: var(--lh-lg);
    font-weight: 600;
  }

  .kit-meta {
    font-size: var(--text-xs);
    color: var(--text-3);
  }

  .kit-subhead {
    font-size: var(--text-md);
    font-weight: 400;
    color: var(--text-2);
  }

  .kit-block {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }

  .kit-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
  }

  .kit-divider {
    height: 1px;
    background: var(--line);
  }

  .output-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--sp-2);
  }

  .kit-list {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
  }

  .demo-row {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    height: var(--h-sm);
    padding: 0 var(--sp-2);
    border-radius: var(--r-sm);
    border: 1px solid transparent;
    color: var(--text-1);
    font-size: var(--text-md);
  }

  .demo-row:hover {
    background: var(--surface-2);
  }

  .demo-row.is-selected {
    background: var(--accent-tint);
    border-color: var(--accent-line);
  }

  .demo-row.is-live {
    background: var(--live-tint);
    border-color: var(--live-line);
  }

  .demo-row.is-next {
    border: 1px dashed var(--text-3);
  }

  .live-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--live);
    margin: 0 var(--sp-1);
    flex-shrink: 0;
  }

  .demo-title {
    flex: 1;
    min-width: 0;
  }

  .demo-count {
    font-size: var(--text-xs);
    color: var(--text-3);
  }

  .slide-cards {
    display: grid;
    grid-template-columns: 1fr;
    gap: var(--sp-2);
  }

  .slide-card {
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: var(--r-md);
    padding: var(--sp-2) var(--sp-3);
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }

  .slide-card.is-live {
    background: var(--live-tint);
    border: 2px solid var(--live);
  }

  .slide-card.is-next {
    border: 1px dashed var(--text-3);
  }

  .slide-card-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
  }

  .slide-num {
    font-size: var(--text-xs);
    color: var(--text-3);
  }

  .slide-lyric {
    margin: 0;
    font-size: var(--text-lg);
    line-height: var(--lh-lg);
    font-weight: 400;
    color: var(--text-1);
  }

  .pop-demo {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }

  .pop-demo p {
    margin: 0;
    font-size: var(--text-md);
    color: var(--text-2);
  }

  .dlg-copy {
    margin: 0;
    font-size: var(--text-md);
    color: var(--text-2);
  }
</style>
