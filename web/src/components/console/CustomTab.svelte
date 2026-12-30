<script>
  import * as icons from '../../lib/icons.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Button from '../../lib/ui/Button.svelte';
  import FormatBar from '../../lib/ui/FormatBar.svelte';
  import { customTextEnds } from '../../lib/customText.js';
  import Icon from '../Icon.svelte';

  const { t, count, server, custom, webPages, themes, drag, dialogs } = useConsole();
</script>

<!-- Side by side; where a language needs more room, the second takes a line of its own. -->
<div class="panel-pad row-gap wrap">
  <Button variant="primary" size="sm" class="btn primary full" style="flex: 1000;" onclick={() => (custom.draft ? (custom.draft = null) : custom.startNew())}>
    {custom.draft ? t('close') : t('new_custom')}
  </Button>
  <Button variant="secondary" size="sm" class="btn web-page-new" style="flex: 1 auto;" title={t('web_new_hint')} onclick={webPages.startNew}>{t('web_new')}…</Button>
</div>
{#if custom.draft}
  <!-- In the Show layout's low library the fields scroll; Save and Cancel are always in sight. -->
  <div class="panel-pad col-gap draft">
    <div class="sub-label">{custom.draft.id == null ? t('new_custom') : t('edit_custom')}</div>
    <input class="input" placeholder={t('title')} bind:value={custom.draft.title} />
    <FormatBar {t} customTags={server.customFormatTags} ends={customTextEnds}>
      <textarea
        class="input"
        rows="7"
        placeholder={t('custom_text_placeholder')}
        bind:value={custom.draft.text}
      ></textarea>
    </FormatBar>
    <div class="hint">{t('custom_split_hint')}</div>
    <input class="input" placeholder={t('credits')} bind:value={custom.draft.credits} />
    <select class="input" bind:value={custom.draft.theme_name}>
      <option value="">{t('theme_default_option')}</option>
      {#each themes.list as th (th.name)}
        <option value={th.name}>{th.name}</option>
      {/each}
    </select>
  </div>
  <div class="panel-pad row-gap end draft-foot">
      <Button variant="ghost" size="sm" class="btn subtle" onclick={() => (custom.draft = null)}>{t('cancel')}</Button>
      <Button variant="primary" size="sm" class="btn primary" onclick={custom.saveDraft} disabled={!custom.draft.title.trim() || !custom.draft.text.trim()}>{t('save')}</Button>
  </div>
{/if}
<div class="list">
  {#each custom.list as c (c.id)}
    <div
      class="list-row"
      draggable="true"
      ondragstart={(e) => drag.start(e, { type: 'custom', id: c.id })}
      ondragend={drag.end}
      oncontextmenu={(e) => dialogs.openContextMenu(e, 'custom', c)}
    >
      <button
        class="row-main"
        onclick={() => custom.open(c.id, false)}
        ondblclick={() => custom.open(c.id, !!server.settings?.double_click_to_live)}
      >
        <div class="row-title">{c.title}</div>
        <div class="row-sub">{c.slide_count} {count(c.slide_count, 'slide_one', 'slide_many')}</div>
      </button>
      <button class="icon-btn" title={t('edit_custom')} onclick={() => custom.edit(c.id)}><Icon path={icons.mdiPencilOutline} size={16} /></button>
      <button class="icon-btn" title={t('add_to_service')} onclick={() => custom.addToService(c.id)}><Icon path={icons.mdiPlaylistPlay} size={16} /></button>
    </div>
  {/each}
</div>

<style>
  @import './console.css';

  .row-gap.end {
    justify-content: flex-end;
  }
  .draft {
    flex: 0 1 auto;
    min-height: 0;
    overflow-y: auto;
  }
  .draft > :global(*),
  .draft textarea {
    flex-shrink: 0;
  }
  .draft-foot {
    flex: none;
    padding-top: var(--sp-1);
    padding-bottom: var(--sp-1);
    border-top: 1px solid var(--line);
  }
  .row-sub {
    font-size: var(--text-xs);
    color: var(--text-2);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    margin-top: var(--sp-1);
  }
</style>
