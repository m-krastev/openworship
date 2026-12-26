<script>
  import { mdiMenuDown, mdiStar, mdiStarOutline, mdiWrenchOutline } from '@mdi/js';
  import { saveFavouritesOnly } from '../../lib/favourites.js';
  import * as icons from '../../lib/icons.js';
  import { useConsole } from '../../lib/console/console.svelte.js';
  import Field from '../../lib/ui/Field.svelte';
  import Menu from '../../lib/ui/Menu.svelte';
  import MenuItem from '../../lib/ui/MenuItem.svelte';
  import Icon from '../Icon.svelte';

  const { t, server, songs, drag, dialogs } = useConsole();

  const SONG_SEARCH_MODES = ['all', 'title', 'lyrics', 'author', 'songbook', 'topic', 'ccli', 'copyright', 'theme'];
  let searchModeBtn = $state.raw(null); // the button, while its menu is open
</script>

<div class="lib-toolbar">
  <button class="icon-btn" title={t('new_song')} onclick={() => dialogs.openSongEditor(null)}>
    <Icon path={icons.mdiPlusCircleOutline} size={16} />
  </button>
  <button class="icon-btn" title={t('edit_song')} disabled={songs.selectedId == null} onclick={() => dialogs.openSongEditor(songs.selectedId)}>
    <Icon path={icons.mdiPencilOutline} size={16} />
  </button>
  <button
    class="icon-btn"
    title={t('delete_song')}
    disabled={songs.selectedId == null}
    onclick={() => { const s = songs.list.find((x) => x.id === songs.selectedId); if (s) songs.remove(s); }}
  >
    <Icon path={icons.mdiDeleteOutline} size={16} />
  </button>
  <button class="icon-btn" title={t('sm_title')} onclick={() => (dialogs.songMaintOpen = true)}>
    <Icon path={mdiWrenchOutline} size={16} />
  </button>
  <span class="tb-sep"></span>
  <button class="icon-btn" title={t('preview')} disabled={songs.selectedId == null} onclick={() => songs.open(songs.selectedId, false)}>
    <Icon path={icons.mdiMagnify} size={16} />
  </button>
  <button class="icon-btn" title={t('send_live')} disabled={songs.selectedId == null} onclick={() => songs.open(songs.selectedId, true)}>
    <Icon path={icons.mdiMonitor} size={16} />
  </button>
  <button class="icon-btn" title={t('add_to_service')} disabled={songs.selectedId == null} onclick={() => songs.addToService(songs.selectedId)}>
    <Icon path={icons.mdiPlaylistPlay} size={17} />
  </button>
</div>
<div class="panel-pad row-gap" style="padding: 6px 8px;">
  <!-- What the search looks in: the field says so while it is empty, the button is lit
       while it isn't the whole song. -->
  <button
    type="button"
    class="icon-btn search-mode"
    class:active-ico={songs.searchMode !== 'all'}
    title={`${t('search_type')}: ${t(`song_search_${songs.searchMode}`)}`}
    aria-label={`${t('search_type')}: ${t(`song_search_${songs.searchMode}`)}`}
    aria-haspopup="menu"
    aria-expanded={!!searchModeBtn}
    onclick={(e) => (searchModeBtn = searchModeBtn ? null : e.currentTarget)}
  >
    <Icon path={icons.mdiMagnify} size={16} /><Icon path={mdiMenuDown} size={14} />
  </button>
  {#if searchModeBtn}
    <Menu class="search-mode-menu" label={t('search_type')} anchor={searchModeBtn} onClose={() => (searchModeBtn = null)}>
      {#each SONG_SEARCH_MODES as m (m)}
        <MenuItem radio checked={songs.searchMode === m} data-mode={m} onclick={() => { searchModeBtn = null; songs.searchMode = m; songs.refresh(); }}>{t(`song_search_${m}`)}</MenuItem>
      {/each}
    </Menu>
  {/if}
  <Field
    class="lib-search"
    size="sm"
    type="search"
    placeholder={(songs.searchMode === 'all' ? t('search') : t(`song_search_${songs.searchMode}`)) + '…'}
    bind:value={songs.query}
    oninput={songs.onSearchInput}
    onkeydown={(e) => {
      if (e.key === 'Enter' && songs.shown.length > 0) {
        e.preventDefault();
        const id = songs.selectedId != null && songs.shown.some((x) => x.id === songs.selectedId) ? songs.selectedId : songs.shown[0].id;
        songs.selectedId = id;
        songs.open(id, e.shiftKey);
      } else if (e.key === 'ArrowDown' && songs.shown.length > 0) {
        e.preventDefault();
        const i = songs.shown.findIndex((x) => x.id === songs.selectedId);
        songs.selectedId = songs.shown[Math.min(songs.shown.length - 1, i + 1)].id;
      } else if (e.key === 'ArrowUp' && songs.shown.length > 0) {
        e.preventDefault();
        const i = songs.shown.findIndex((x) => x.id === songs.selectedId);
        songs.selectedId = songs.shown[Math.max(0, i - 1)].id;
      }
    }}
  />
  <button
    class="icon-btn fav-filter"
    class:active-ico={songs.favouritesOnly}
    aria-pressed={songs.favouritesOnly}
    title={t('fav_filter')}
    onclick={() => { songs.favouritesOnly = !songs.favouritesOnly; saveFavouritesOnly(songs.favouritesOnly); }}
  >
    <Icon path={songs.favouritesOnly ? mdiStar : mdiStarOutline} size={16} />
  </button>
</div>
<div class="list compact-list songs-list">
  {#if songs.favouritesOnly && songs.shown.length === 0}
    <div class="empty-hint">{songs.query.trim() ? t('fav_none_match') : t('fav_empty')}</div>
  {/if}
  {#each songs.shown as s (s.id)}
    <button
      class="compact-row"
      class:fav={songs.favourites.has(s.id)}
      class:selected={songs.selectedId === s.id}
      draggable="true"
      ondragstart={(e) => drag.start(e, { type: 'song', id: s.id })}
      ondragend={drag.end}
      onclick={() => { songs.selectedId = s.id; if (server.settings?.preview_on_library_click) songs.open(s.id, false); }}
      ondblclick={() => songs.open(s.id, !!server.settings?.double_click_to_live)}
      oncontextmenu={(e) => { songs.selectedId = s.id; dialogs.openContextMenu(e, 'song', s); }}
      title={s.authors ? `${s.title} (${s.authors})` : s.title}
    >
      <!-- The star: a click stars / unstars the song (also in the context menu). Not a
           nested button (invalid inside the row's button); the row stays one control. -->
      <!-- svelte-ignore a11y_click_events_have_key_events a11y_no_static_element_interactions -->
      <span
        class="fav-star"
        title={songs.favourites.has(s.id) ? t('fav_remove') : t('fav_add')}
        onclick={(e) => { e.stopPropagation(); songs.toggleFavourite(s); }}
        ondblclick={(e) => e.stopPropagation()}
      ><Icon path={songs.favourites.has(s.id) ? mdiStar : mdiStarOutline} size={13} /></span>
      <span class="song-text">{#if songs.searchMode === 'songbook' && s.songbooks}<span class="row-muted">{s.songbooks} ·</span>{' '}{/if}{s.title}{#if s.authors}<span class="row-muted song-authors">({s.authors})</span>{/if}</span>
    </button>
  {/each}
</div>

<style>
  @import './console.css';

  .search-mode {
    width: auto;
    padding: 0 3px 0 6px;
    flex-shrink: 0;
  }
  .tb-sep {
    width: 1px;
    height: 16px;
    background: var(--border);
    margin: 0 4px;
  }
  .song-text {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .song-authors {
    margin-left: 7px;
  }

  /* Song favourites: a filled amber star; the outline shows on hover / selection only. */
  .fav-star {
    flex-shrink: 0;
    display: inline-grid;
    place-items: center;
    width: 15px;
    height: 15px;
    margin-left: -3px;
    color: var(--muted);
    opacity: 0;
    cursor: pointer;
  }
  .compact-row:hover .fav-star,
  .compact-row.selected .fav-star {
    opacity: 0.7;
  }
  .fav-star:hover {
    opacity: 1 !important;
    color: #fbbf24;
  }
  .compact-row.fav .fav-star {
    opacity: 1;
    color: #fbbf24;
  }
  .fav-filter {
    flex-shrink: 0;
  }
</style>
