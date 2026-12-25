<script>
  // The themes: in Settings > Themes, and next to the service with View > Themes.
  import { api } from '../../lib/api.js';
  import * as icons from '../../lib/icons.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Field from '../../lib/ui/Field.svelte';
  import Icon from '../Icon.svelte';

  const { t, server, themes, drag, dialogs } = useConsole();
</script>

<div class="panel themes-panel">
  <div class="deck-head themes-head">
    <strong>{t('themes')} ({themes.list.length})</strong>
    <div class="row-gap">
      <button class="icon-btn" title={t('new_theme')} onclick={() => themes.openEditor(null)}>
        <Icon path={icons.mdiPlusCircleOutline} size={15} />
      </button>
      {#if themes.selected || server.defaultTheme}
        <button class="icon-btn" title={t('edit_theme')} onclick={() => themes.openEditor(themes.selected || server.defaultTheme)}>
          <Icon path={icons.mdiPencilOutline} size={15} />
        </button>
        <button class="icon-btn" title={t('duplicate_theme')} onclick={() => themes.duplicate(themes.selected || server.defaultTheme)}>
          <Icon path={icons.mdiContentCopy} size={15} />
        </button>
      {/if}
      <button
        class="icon-btn theme-delete"
        title={t('delete_theme')}
        disabled={!themes.selected || themes.selected === server.defaultTheme}
        onclick={() => themes.remove(themes.selected)}
      >
        <Icon path={icons.mdiDeleteOutline} size={15} />
      </button>
      <button
        class="icon-btn"
        title={t('set_default_theme')}
        disabled={!themes.selected || themes.selected === server.defaultTheme}
        onclick={() => api.setDefaultTheme(themes.selected)}
      >
        <Icon path={icons.mdiStarOutline} size={15} />
      </button>
      <span class="tool-sep" aria-hidden="true"></span>
      <button class="icon-btn" title={t('import_theme_tip')} onclick={themes.importFiles}>
        <Icon path={icons.mdiImport} size={15} />
      </button>
      <button
        class="icon-btn"
        title={t('export_theme_tip')}
        disabled={!themes.selected && !themes.multi.length}
        onclick={() => themes.exportSelected()}
      >
        <Icon path={icons.mdiExport} size={15} />
      </button>
    </div>
  </div>
  <div class="panel-pad" style="padding-bottom: 4px;">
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
        draggable="true"
        ondragstart={(e) => drag.start(e, { type: 'theme', name: th.name })}
        ondragend={drag.end}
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
    margin: 0 2px;
    background: var(--border);
  }

  /* Six tools (OpenLP's Theme Manager toolbar) fit beside the title in the 300px column. */
  .deck-head.themes-head {
    padding-inline: 8px;
    gap: 4px;
  }
  .themes-head strong {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .themes-head .row-gap {
    gap: 2px;
  }
  .themes-head .icon-btn {
    width: 24px;
    height: 24px;
  }
  .theme-row {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 8px;
    background: transparent;
    border: 1px solid transparent;
    border-radius: var(--r-sm);
    padding: 4px 6px;
    text-align: left;
  }
  .theme-row:hover {
    background: var(--panel-2);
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
    color: var(--muted);
  }
  .theme-thumb {
    width: 56px;
    height: 36px;
    object-fit: cover;
    border-radius: 3px;
    border: 1px solid var(--border);
    flex-shrink: 0;
  }
  .theme-name {
    font-size: var(--text-sm);
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
