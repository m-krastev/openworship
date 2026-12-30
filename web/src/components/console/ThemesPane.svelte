<script>
  // The themes, in Settings > Themes.
  import { api } from '../../lib/api.js';
  import * as icons from '../../lib/icons.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Field from '../../lib/ui/Field.svelte';
  import Icon from '../Icon.svelte';

  const { t, server, themes, dialogs } = useConsole();
</script>

<div class="panel themes-panel">
  <div class="deck-head themes-head">
    <strong>{t('themes')} ({themes.list.length})</strong>
    <div class="row-gap">
      <button class="icon-btn" title={t('new_theme')} onclick={() => themes.openEditor(null)}>
        <Icon path={icons.mdiPlusCircleOutline} size={16} />
      </button>
      {#if themes.selected || server.defaultTheme}
        <button class="icon-btn" title={t('edit_theme')} onclick={() => themes.openEditor(themes.selected || server.defaultTheme)}>
          <Icon path={icons.mdiPencilOutline} size={16} />
        </button>
        <button class="icon-btn" title={t('duplicate_theme')} onclick={() => themes.duplicate(themes.selected || server.defaultTheme)}>
          <Icon path={icons.mdiContentCopy} size={16} />
        </button>
      {/if}
      <button
        class="icon-btn theme-delete"
        title={t('delete_theme')}
        disabled={!themes.selected || themes.selected === server.defaultTheme}
        onclick={() => themes.remove(themes.selected)}
      >
        <Icon path={icons.mdiDeleteOutline} size={16} />
      </button>
      <button
        class="icon-btn"
        title={t('set_default_theme')}
        disabled={!themes.selected || themes.selected === server.defaultTheme}
        onclick={() => api.setDefaultTheme(themes.selected)}
      >
        <Icon path={icons.mdiStarOutline} size={16} />
      </button>
      <span class="tool-sep" aria-hidden="true"></span>
      <button class="icon-btn" title={t('import_theme_tip')} onclick={themes.importFiles}>
        <Icon path={icons.mdiImport} size={16} />
      </button>
      <button
        class="icon-btn"
        title={t('export_theme_tip')}
        disabled={!themes.selected && !themes.multi.length}
        onclick={() => themes.exportSelected()}
      >
        <Icon path={icons.mdiExport} size={16} />
      </button>
    </div>
  </div>
  <div class="panel-pad">
    <Field
      size="sm"
      icon={icons.mdiMagnify}
      type="search"
      placeholder={t('filter_themes')}
      bind:value={themes.query}
    />
  </div>
  <div class="list themes-list">
    {#each themes.shown as th (th.name)}
      <button
        class="theme-row"
        class:selected={themes.multi.length ? themes.multi.includes(th.name) : themes.selected === th.name}
        class:is-default={server.defaultTheme === th.name}
        onclick={(e) => themes.click(e, th.name)}
        ondblclick={() => themes.openEditor(th.name)}
        oncontextmenu={(e) => { if (!themes.multi.includes(th.name)) themes.multi = []; themes.selected = th.name; dialogs.openContextMenu(e, 'theme', th); }}
        title={t('theme_row_hint')}
      >
        {#if th.thumb_url}
          <img class="theme-thumb" src={th.thumb_url} alt={th.name} loading="lazy" />
        {:else}
          <div class="theme-thumb swatch" style="background: {th.background_color};"></div>
        {/if}
        <span class="theme-name">{th.name}{#if server.defaultTheme === th.name} <em class="default-tag">({t('default_short')})</em>{/if}</span>
      </button>
    {/each}
    {#if themes.shown.length === 0}
      <div class="empty-hint">{t('no_themes')}</div>
    {/if}
  </div>
</div>

<style>
  @import './console.css';

  .tool-sep {
    width: 1px;
    height: 16px;
    margin: 0 var(--sp-1);
    background: var(--line-strong);
  }

  /* Six tools (OpenLP's Theme Manager toolbar) fit beside the title in the 300px column. */
  .deck-head.themes-head {
    padding-inline: var(--sp-2);
    gap: var(--sp-1);
  }
  .themes-head strong {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .themes-head .row-gap {
    gap: var(--sp-1);
  }
  .themes-head .icon-btn {
    width: 24px;
    height: 24px;
  }
  .theme-row {
    width: 100%;
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    background: transparent;
    border: 1px solid transparent;
    border-radius: var(--r-sm);
    padding: var(--sp-1) var(--sp-2);
    text-align: left;
  }
  .theme-row:hover {
    background: var(--surface-3);
  }
  .theme-row.selected {
    background: var(--accent-tint);
    border-color: var(--accent);
  }
  .theme-row.is-default .theme-name {
    font-weight: 600;
  }
  .default-tag {
    margin-left: 0.3em;
    font-style: normal;
    font-weight: 400;
    color: var(--text-2);
  }
  .theme-thumb {
    width: 56px;
    height: 40px;
    object-fit: cover;
    border-radius: var(--r-sm);
    border: 1px solid var(--line-strong);
    flex-shrink: 0;
  }
  .theme-name {
    font-size: var(--text-md);
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
