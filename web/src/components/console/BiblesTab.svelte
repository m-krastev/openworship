<script>
  import * as icons from '../../lib/icons.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Button from '../../lib/ui/Button.svelte';
  import Field from '../../lib/ui/Field.svelte';
  import Icon from '../Icon.svelte';

  const { t, server, bibles, drag, dialogs } = useConsole();
</script>

{#if bibles.list.length === 0}
  <div class="panel-pad col-gap" style="align-items: flex-start; padding-top: 16px;">
    <div style="font-weight: 600; color: var(--text-1);">{t('bibles_empty_title')}</div>
    <div class="hint">{t('bibles_empty_hint')}</div>
    <Button variant="primary" size="sm" class="btn primary" onclick={() => (dialogs.bibleImportOpen = true)}>
      {t('bibles_empty_btn')}
    </Button>
  </div>
{:else}
<div class="panel-pad col-gap">
  <label class="field-row">
    <span>{t('bible_version')}</span>
    <select class="input" bind:value={bibles.selected} onchange={() => { if (!bibles.keepResults) bibles.clear(); }}>
      {#each bibles.list as b}
        <option value={b.id}>{b.name}{b.download_source ? ` (${t('bible_web_tag')})` : ''}</option>
      {/each}
    </select>
  </label>
  {#if server.settings?.bible_display_second !== false}
    <label class="field-row">
      <span>{t('bible_second')}</span>
      <select class="input" bind:value={bibles.second}>
        <option value="">— {t('none')} —</option>
        {#each bibles.list.filter((b) => b.id !== bibles.selected) as b}
          <option value={b.id}>{b.name}{b.download_source ? ` (${t('bible_web_tag')})` : ''}</option>
        {/each}
      </select>
    </label>
  {/if}
  <Field
    size="sm"
    type="search"
    placeholder={t('bible_placeholder')}
    bind:value={bibles.input}
    onkeydown={(e) => {
      if (e.key === 'Enter') bibles.lookup(e.shiftKey);
    }}
  />
  <div class="row-gap">
    <Button variant="primary" size="sm" class="btn primary" onclick={() => bibles.lookup(false)}>{t('search')}</Button>
    <label class="check" title={t('bible_keep_hint')}>
      <input type="checkbox" bind:checked={bibles.keepResults} /> {t('bible_keep')}
    </label>
    {#if bibles.results.length > 0}
      <Button variant="ghost" size="sm" class="btn subtle" style="margin-left: auto;" onclick={bibles.clear}>{t('clear')}</Button>
    {/if}
  </div>
  {#if bibles.results.length > 0}
    <div class="lib-toolbar" style="padding: 2px 0; border: none; background: transparent;">
      <button
        class="icon-btn"
        title={t('preview')}
        onclick={() => bibles.send('preview')}
      ><Icon path={icons.mdiMagnify} size={15} /></button>
      <button
        class="icon-btn"
        title={t('send_live')}
        onclick={() => bibles.send('live')}
      ><Icon path={icons.mdiMonitor} size={15} /></button>
      <button
        class="icon-btn"
        title={t('add_to_service')}
        onclick={() => bibles.send('service')}
      ><Icon path={icons.mdiPlaylistPlay} size={16} /></button>
      <span class="hint" style="margin-left: auto;">
        {bibles.picked.length > 0
          ? `${bibles.picked.length} / ${bibles.results.length}`
          : bibles.status}
      </span>
    </div>
  {:else if bibles.status}
    <div class="hint">{bibles.status}</div>
  {/if}

  {#if server.recentPassages.length > 0 && bibles.results.length === 0}
    <div class="sub-label">{t('recent_passages')}</div>
    <div class="chip-wrap">
      {#each server.recentPassages as rp}
        <button
          class="chip"
          draggable="true"
          ondragstart={(e) => drag.start(e, { type: 'bible_recent', rec: rp })}
          ondragend={drag.end}
          onclick={() => bibles.openRecent(rp, false)}
          ondblclick={() => bibles.openRecent(rp, !!server.settings?.double_click_to_live)}
        >
          {rp.reference}
        </button>
      {/each}
    </div>
  {/if}
</div>

{#if bibles.results.length > 0}
  <div class="list bible-verse-list">
    {#each bibles.results as hit, idx (hit.id)}
      <button
        class="verse-list-row"
        class:selected={bibles.picked.includes(idx)}
        draggable="true"
        ondragstart={(e) => drag.start(e, { type: 'bible_hit', meta: hit.bible_meta, idx })}
        ondragend={drag.end}
        onclick={(e) => bibles.selectRow(idx, e)}
        ondblclick={() => bibles.send(server.settings?.double_click_to_live ? 'live' : 'preview', idx)}
        oncontextmenu={(e) => {
          if (!bibles.picked.includes(idx)) {
            bibles.picked = [idx];
            bibles.anchor = idx;
          }
          dialogs.openContextMenu(e, 'bible_verse', { idx, hit });
        }}
      >
        <div class="verse-ref-line">{hit.verse_ref}</div>
        <div class="verse-preview-line">{hit.text}</div>
      </button>
    {/each}
  </div>
{/if}
{/if}

<style>
  @import './console.css';

  .field-row {
    display: grid;
    grid-template-columns: 64px 1fr;
    align-items: center;
    gap: 6px;
    font-size: var(--text-sm);
    color: var(--muted);
  }
  .bible-verse-list {
    display: flex;
    flex-direction: column;
    gap: 1px;
    padding: 2px 4px 8px;
  }
  .verse-list-row {
    width: 100%;
    text-align: left;
    background: transparent;
    border: 1px solid transparent;
    border-bottom: 1px solid rgba(255, 255, 255, 0.05);
    border-radius: var(--r-xs);
    padding: 6px 8px;
    color: var(--text);
    cursor: pointer;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .verse-list-row:where(:nth-of-type(even)) {
    background: rgba(255, 255, 255, 0.035);
  }
  .verse-list-row:hover {
    background: rgba(255, 255, 255, 0.06);
  }
  .verse-list-row.selected {
    background: var(--accent-tint);
    border-color: var(--accent);
    color: var(--text-1);
  }
  .verse-ref-line {
    font-size: var(--text-sm);
    font-weight: 600;
    line-height: 1.25;
  }
  .verse-preview-line {
    font-size: var(--text-xs);
    color: var(--muted);
    line-height: 1.3;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .verse-list-row.selected .verse-preview-line {
    color: rgba(255, 255, 255, 0.88);
  }
</style>
